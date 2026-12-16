# The canvas window — mounting what is visible

`WorldWindow` mounts the items a `PlaneView` shows and nothing else. The coordinate space itself is
`canvas.md`; this file is the budget on top of it.

**The mounted count is the budget.** 1 000 items is ~1.5 ms of compile before layout and shaping;
10 000 is a missed frame; a document is unmountable. That is why the plane has no overscan and the
window is a separate capability.

**The contract is a constraint on items, not a mode.** An item is a subtree whose placement is
authoritative and whose layout does not depend on siblings outside it — in practice a `<node>`. A
window mounts items; it never stitches a flowed container back together, because a `row` mounting one
of three children lays that child out at the row's start and the same defect reaches intrinsic sizing,
wrapping, group opacity and masks. Hierarchical virtualization is therefore composition: a frame too
large to mount whole gives its own children to its own window.

Measured, from `perf-work.md`'s arms: the compile walk is 0.29 µs per node per frame; a rebuild that
changes nothing costs 3.3 µs per node; a remount of painted rows is 680 ms a frame at 8 001 dirtied
nodes; the damage walk is ~400 ns per visited node; a pan is a retained-copy translation while a zoom
cannot be served by one, so **hysteresis is load-bearing** — `visible_world()` changes on every zoom
event, and without it a pinch remounts continuously.

## p1

- [ ] 📊 **`canvas_plane`: one workload in the existing harness, re-axed to mounted items** — four arms
  one axis apart in `crates/bench/riode-bench/`: `pan` (camera translating, window static), `zoom`
  (camera crossing raster buckets, window churning), `edit` (one node moving) and `static` (the
  per-frame floor). Sweep **mounted** items per raster bucket, not document size.
  - Why: every rule above is a claim about `dirtied_nodes` and `scene_ops`, and neither has an arm that
    varies them; the earlier version of this item swept logical document size, which the window decouples
    from cost by construction.
  - Where: `crates/bench/riode-bench/src/{config,runner,recorder,report}.rs`, `bench/` manifests,
    `runtime/diagnostics.rs`, wgpu `renderer/encode_census.rs`.
  - Gate: one-factor sweeps vary mounted items, overlap, mutation rate and zoom independently and report
    warmup, samples and host; the two reads that decide the rules — `dirtied_nodes` across a bucket
    crossing stays window-sized, `scene_ops` against document size stays flat. Demand
    `dirtied_nodes`, `layout_visits`, `scene_ops`, `compile_ns`, `plan_ns`, `draw_calls`, `layers`,
    `raster_level` — not frame time, which this host cannot be trusted with.
  - Needs: `<plane>` — the arms need a camera to move.
  - **Recorded 2026-12-16: the shape the arms have to reproduce.** A throwaway headless probe drove
    the real `examples/draw` page (debug build, 1200 × 800, one rectangle; not a harness arm) and
    read, per frame: **pan** 0.50 ms p50 / 98 % repaint / 1 command / 0 layers; **drag one shape**
    3.74 ms p50, 8.2 p95, 10.1 max / **6 % repaint** / **11 commands and 6 surface draws**;
    **wheel zoom** 4.22 p50 / 12.5 p95 / **25.2 max with 17.9 ms of drain in that frame**. Three
    things for the `edit` and `zoom` arms to answer, none of them answered here: why a 6 %-damage
    drag re-emits eleven commands (the page owns the dragged value, so every rebuild re-emits the
    chrome — `perf-work.md`'s value-identity and no-op-rebuild items are its framework half), why
    `dirtied_nodes` is ten for one moved rectangle while `reactive_bindings` is three, and what the
    zoom frame spends 17.9 ms of drain on. The arms must also print `input_wait`
    (`runtime/diagnostics.rs`), because the owner's report is a click that takes a second and the
    frame table above cannot produce one.

- [ ] 📊 **`frame.raster_level`** — the effective scale bucket a frame was rasterized at, printed by the
  encode census beside the pass split it already reports.
  - Why: V1 exposes no rasterization prop on the plane, on purpose — an author configuring a coordinate
    space should not choose a glyph ladder. This counter is what would justify one later, and it is what
    turns "zoom looks worse at 30 %" into a number at a crossing.
  - Where: `renderer/encode_census.rs`, `renderer/scene/frame_setup.rs::trace_census`, the plane's
    effective scale on core's side.
  - Gate: a zoom sweep reports the crossings and the `compile_ns` at each one.
  - Needs: `<plane>`.

- [ ] 🧭 **`WorldWindow` + `ItemSet`** — the window is a child segment, not a container: an `ItemSet`
  (`revision`, allocation-free `for_each_inside`, optional `extent`), overscan and hysteresis in screen
  px, `keep_mounted` for the selection and the item being edited, `reach` for prefetch, and
  `mounted(build) -> ChildSegment`.
  - Why: without it a plane can only be as large as a frame allows, which is the one thing a canvas is
    for.
  - Where: `crates/primitives/src/scroll/window/` (the derivation, `Span`, `Reach` and scope discipline
    already exist there), the plane's context; `primitives/src/plane/` for the set trait and `Item`.
  - Gate: `dirtied_nodes` across a zoom sweep remounts at boundary crossings and not per event;
    `scene_ops` stays proportional to the window rather than to the document; an insertion inside the
    viewport mounts without a pan, which is the `revision` read.
  - Needs: `<plane>`, `<node>`, and the baselines above.

  ```rust
  // before — every shape is mounted, so the board is a document
  for (index, shape) in shapes key={|shape: &Placed| shape.id} { … }

  // after — the window asks the set what is inside, and mounts that
  {window.mounted(|item| view! { <node x={item.world.x} y={item.world.y} w={item.world.w} h={item.world.h}> … })}
  ```

## p2

- [ ] 🔬 **Raster policy at a bucket crossing** — decide, per content kind, what a crossing
  regenerates: glyph resolution at the effective device scale, projected tessellation error for Bézier
  paths, mip selection for images, filter resolution for shadows, texture resolution for cached
  subtrees.
  - Why: the alternative is the prop §6 refuses, and one ladder cannot serve all five — so the engine
    picks, and the choice needs an error bound rather than a taste.
  - Where: `scene/`, the wgpu geometry, text and uniform paths, `renderer/scene_build/`.
  - Gate: the counter above at each crossing, plus a stated error bound per content kind; the frame's
    `compile_ns` and `raster_ns` at the crossing against the bucket either side.
  - Needs: `frame.raster_level`.

- [ ] 🔬 **Answer accessibility for an unmounted item [M]** — a windowed document exposes only what is
  mounted, so a screen reader sees "3 items" of a 412-item document. Choose between an app-supplied
  collection description read at the plane, an accessibility-only mount of a bounded neighbourhood, or
  declaring windowed collections out of scope; then state it in the contract.
  - Why: it is a correctness gap created by the performance work, not a missing nicety, and a `label` on
    the plane is not an answer to "3 of 412".
  - Where: `a11y/{tree,mod}.rs`, the plane's context, `crates/riode/tests/` probes.
  - Gate: a probe walks the accessibility tree of a windowed document and reports the declared
    collection size, the mounted subset and the focus behaviour when the selection leaves the window.
  - Needs: `WorldWindow`.

## p3

- [!] 🔬 **Batching and GPU-resident scene data — deferred, the measurement answered it.** The audit's
  measurement half landed (`frame.draw_calls` 2 051 → 4 at 2 048 boxes, `frame.raster_ns` 4.49 → 3.28 ms
  after the two copies of work were removed) and the residue is filed where it lives: `perf-work.md`'s
  "one op per element" item, which is a page of one style emitting an op per element at ~0.4-0.8 µs in
  each of scene build, plan and encode. Kept here so the next reader does not re-file the measurement.
  - Why: it is the item that looks like the canvas's problem and is not, and the residue is owned
    by another file.

- [!] 🔬 **Occlusion and GPU-driven rendering [XL] — dismissed 2026-12-16, the measurement answered it.**
  At 2 048 boxes the frame submits **four** draws and the scene pass is **0.17-0.33 ms** against a
  4.7-8 ms frame, so a draw costs 0.19 ms of GPU on this adapter and the frame is CPU submission.
  Front-to-back coverage, compute visibility, persistent GPU scene buffers and indirect draws buy a
  component with thirty times the headroom. It re-opens only if a workload shows `frame.gpu_scene_ns`
  approaching the frame budget, which no arm does.
  - Why: it is the most plausible-sounding wrong answer for a large canvas, and a
    dismissed item with its number is cheaper than the argument.
