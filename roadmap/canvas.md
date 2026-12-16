# Large-scene canvas

Investigate a general canvas capability for large, zoomable scenes. Keep the logical UI tree,
layout ownership and accessibility semantics distinct from any renderer-specific spatial index or
visual representation. Do not equate an element with a draw call, resource, or cached texture.
Shared publication, generation consistency, resource budgets and differential-render probes are
specified in `render-architecture.md`; temporal scheduling and broad benchmark tooling are in
`perf-work.md`.

Existing foundations to build on rather than duplicate: app-defined `Arranger` for child placement;
`ScrollWindow::cells` for two-axis track windowing and overscan; custom `Primitive` for leaf drawing;
`SceneChunk` retained command streams; a 64-logical-pixel tile mask/index for damage selection;
viewport subtree culling; and wgpu draw planning with compatible instancing/merging and persistent
buffers. The scene tile index is not a world-space object index, and none of these alone provides a
general canvas component.

Complexity estimates include correctness and compatibility work: **S** bounded subsystem, **M**
existing seams across modules, **L** cross-crate/index or API work, **XL** new rendering architecture.

## p1

- [ ] 🧭 **Project a subtree: `<plane>`, `<node>`, `PlaneView` [L]** — The settled design, freed
  2026-12-16 (working note: `canvas-research.md`, untracked by this repo — the decisions below are the
  durable half): a `plane` container whose camera is a prop over
  a writable `Signal<Camera>` or a derived `Computed<Camera>` (owned when absent), a `node` whose
  placement is `f64` world coordinates, and a `PlaneView` published post-layout to a `ViewRef`
  attached with `bind_view=`. Everything inside the plane is projected; everything outside keeps
  ordinary DSL semantics, so screen-space chrome is a sibling and there is no escape attribute.
  - Why: nothing can be projected without it, and the alternative — a `<canvas>` that owns items,
    mounting and picking — is a second widget toolkit and a second scene graph: its `items` prop is
    either a flattened duplicate of the app's tree or a tree beside `TreeArena`, and a `cell`
    callback is laid out in the parent's flow, in screen units, so nested frames land in the wrong
    space.
  - Settled, so it is not re-litigated: the camera's `origin` is the **viewport corner**, which is
    what makes `Camera::IDENTITY` the identity and a static plane agree with ordinary layout;
    clamping is per-plane and never written back, so two planes may share one camera with different
    bounds (the camera is intent, the view is resolved); a camera op takes the camera it replaces, so
    consecutive input events compose instead of each reading a resolved snapshot; and `x`/`y` mean
    world placement on `<node>` while they remain pose on `<g>`, which needs a build-time diagnostic
    because the two are indistinguishable by type.
  - Where: `crates/primitives/src/group/` (tag and props), the vocabulary table,
    `dsl/{container_def,placement}.rs`, `reactive/hooks.rs` (`use_camera`), and the transform the
    camera writes in `pipeline/compile/`.
  - Likely files: `crates/core/riode-core/src/{foundation/{camera.rs,world.rs},dsl/{placement.rs,container_def.rs,surface.rs},pipeline/compile/{emit.rs,hierarchy.rs},reactive/hooks.rs}`; `crates/primitives/src/group/{mod.rs,props.rs,syntax/*.rs}`; `crates/primitives/vocabulary/src/props/table.rs`.
  - Gate: a headless probe reads world→viewport through layout with the camera's origin at 1e8 and
    gets sub-pixel agreement; a static `<plane>` places a child where ordinary layout would; a
    `ViewRef` reads `None` before the first layout and its publication never re-enters layout.
  - Needs: landed — `foundation/{camera,world}.rs` hold `Camera`, `WorldPoint` and `WorldRect` with
    12 tests pinning identity, cursor-anchored zoom, composed zooms and `f64` precision.

- [ ] 🧭 **`WorldWindow`: mount what is visible, and nothing else [L]** — A child segment, not a
  container, derived from `PlaneView` and an app-owned `ItemSet` (`revision`, `for_each_inside`,
  `extent` — allocation-free and object-safe). Overscan and hysteresis in screen px; `keep_mounted`
  for the selection and the item being edited; `reach` for prefetch.
  - Why: at the measured 0.29 µs per node of compile and 0.4-0.8 µs per op of scene build, plan and
    encode, a document is unmountable and only a window is: 1 000 items is ~1.5 ms, 10 000 is a
    missed frame.
  - Contract, and the reason there is no `preserve_ancestors`: an item must be a subtree whose
    placement is authoritative and whose layout does not depend on siblings outside it — in practice
    a `node`. Stitching a flowed container back together from the visible subset re-arranges its
    children (a `row` with one child mounted lays that child out first), and the same defect reaches
    intrinsic sizing, text wrapping, group opacity and masks. Hierarchical virtualization is
    therefore composition: the set returns independently mountable frames, and a frame too large to
    mount whole gives its own children to its own window.
  - Where: `crates/primitives/src/scroll/window/` (the derivation, `Span`, `Reach` and scope
    discipline are already there), the plane's context.
  - Likely files: `crates/primitives/src/scroll/window/{mod.rs,derived.rs,segment.rs,reach.rs}`; new `crates/primitives/src/plane/{window.rs,item_set.rs}`; `crates/bench/riode-bench/` for the arms.
  - Gate: `frame.dirtied_nodes` across a zoom sweep remounts at boundary crossings and not per event;
    `frame.scene_ops` stays proportional to the window rather than to the document; an insertion
    inside the viewport mounts without a pan (the `revision` read).
  - Needs: `<plane>`/`PlaneView`.

- [ ] 📊 **Establish large-scene scaling baselines [M]** — Benchmark 1k/10k/100k/1M logical items
  with constant viewport and vary sparse visibility, overlap, primitive mix, zoom/pan, edits and
  interaction. Separate layout visits, compile traversal, visibility tests, hit-test candidates,
  draw planning, draw calls, GPU time, upload bytes, allocations and memory.
  - Why: the pixel budget limits output resolution, not tree traversal, overdraw, layout or memory;
    no optimization should be justified by item count or average FPS alone.
  - Where: `crates/bench/riode-bench/`, workload manifests under `bench/`, `crates/core/riode-core/src/runtime/diagnostics.rs`,
    wgpu `renderer/encode_census.rs`.
  - Likely files: `crates/bench/riode-bench/src/{config.rs,runner.rs,recorder.rs,report.rs}`; `crates/core/riode-core/src/runtime/diagnostics.rs`; `crates/engines/riode-engine-wgpu/src/renderer/encode_census.rs`; new workload manifests under `bench/`.
  - Gate: reproducible one-factor sweeps vary total/visible/modified items, overlap, mutation rate,
    cache working set, input frequency and zoom independently; report warmup, samples and host/GPU.
  - Needs: extend `perf-work.md`'s scenario and report infrastructure; do not build a parallel harness.

## p2

- [ ] 🔬 **Measure scene traversal and spatial-query limits [L]** — Trace the current tree walk,
  viewport culling, chunk selection and pointer hit testing on large canvas-shaped trees. Evaluate a
  world-space broad-phase index for render visibility and hit tests, preserving painter order and
  updating only changed bounds. Compare logical-item, layout/subtree and renderer-scene index levels;
  benchmark linear scan, incremental maintenance and bulk rebuild across mutation rates and
  distributions. Prefer stable local/world bounds and inverse-transform viewport queries over
  rewriting every indexed bound when an ancestor camera moves.
  - Why: `TileChunkIndex` is a screen-tile index for damage candidates, built after scene chunks
    exist; it cannot avoid visiting all children inside a visible canvas parent. `input::hit` walks
    child layers in reverse paint order and has no spatial index.
  - Where: `pipeline/compile/{partition,hierarchy,stacking}.rs`, `scene/{chunk_index,tiles}.rs`,
    wgpu `renderer/scene_build/{selection,rasterize}.rs`, `input/hit.rs`, `tree/arena.rs`.
  - Likely files: `crates/core/riode-core/src/{pipeline/compile/{partition.rs,hierarchy.rs,stacking.rs},scene/{chunk_index.rs,tiles.rs},input/{hit.rs,hit_tests.rs},tree/arena.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/scene_build/{selection.rs,rasterize.rs}`; new spatial-index probes beside these tests.
  - Gate: compare query and maintenance cost against linear traversal for sparse, clustered,
    overlapping and moving items; prove conservative bounds, nested transforms/clips, removal and
    z-order. Select an index only where a measured crossover exists.
  - Needs: large-scene baseline and canvas contract.

- [ ] 🔬 **Evaluate camera transforms and screen-space detail [M]** — Determine whether pan/zoom can
  remain a transform/uniform update with bounded visibility work, and where device-pixel ratio,
  text hinting, snapping, stroke width and curve tessellation require regeneration. Compare projected
  screen-space error against distance-based thresholds.
  - Why: rebuilding layout or tessellating every path on each zoom can dominate interaction, while
    a stale low-resolution representation can visibly blur or shift.
  - Where: `tree/pose.rs`, `scene/chunk.rs`, `scene/snap.rs`, compile hierarchy and wgpu geometry,
    text and uniform paths.
  - Likely files: `crates/core/riode-core/src/{tree/pose.rs,foundation/transform.rs,scene/{chunk.rs,snap.rs},pipeline/compile/hierarchy.rs}`; `crates/engines/riode-engine-wgpu/src/{renderer/buffers/uniforms.rs,renderer/scene_pass/mod.rs,command/text.rs}`.
  - Gate: zoom/pan benchmark separates layout, tessellation, uploads and composition; define exact
    invalidation rules and error bounds before adopting LOD.
  - Needs: canvas contract and baseline.

- [ ] 📊 **Assert world-coordinate precision instead of bounding it [S]** — Decided 2026-12-16: the
  camera's origin is the only unbounded coordinate in the system, so it is `f64` and every downstream
  conversion subtracts it before casting to `f32`; a `<node>`'s placement is `f64` for the same reason.
  Layout already keeps a box's position parent-relative (`dsl/placement.rs`), so no other value needs
  the wider type. What is left is the assertion.
  - Why: `f32` spacing at world 1e8 is 8 units, so a document there cannot express adjacent positions
    if any coordinate outside the camera carries the magnitude. That is a fact to pin, not to study.
  - Where: `foundation/{camera.rs,world.rs}` (the rebase), `foundation/transform.rs` and the wgpu
    uniform path for the final cast.
  - Likely files: `crates/core/riode-core/src/foundation/{camera_tests.rs,world_tests.rs,transform.rs}`;
    `crates/engines/riode-engine-wgpu/src/renderer/buffers/uniforms.rs`.
  - Gate: numeric tests sweep world extents to 1e9, zoom and DPR, bound world-to-screen error, and
    prove a camera move of a million units costs no reindexing.
  - Needs: landed — `Camera::to_viewport`/`to_world` are the rebase, and
    `camera_tests::the_world_origin_keeps_f32_output_at_pixel_precision` pins it.

- [ ] 🔬 **Audit batching and GPU-resident scene data [M]** — Measure existing compatible draw
  merging, instanced material lanes, persistent buffer rings, upload volume and painter-order barriers
  on canvas workloads; measure whether hot traversal needs a compact bounds/transform/flags layout
  separate from rich logical nodes. Identify the remaining CPU submission or upload bottleneck before
  proposing broader instance storage or GPU-driven culling.
  - Why: wgpu already merges compatible draws and stages instance geometry, but arbitrary overlap,
    transparency, texture/material changes and layers constrain reordering.
  - Where: `crates/engines/riode-engine-wgpu/src/command/batch/plan/`,
    `renderer/{buffers,upload,scene,encode_census}.rs`, `renderer/material_runner/surface.rs`.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{command/batch/plan.rs,command/batch/plan/run_index.rs,renderer/buffers/{grow.rs,staging.rs},renderer/upload.rs,renderer/scene.rs,renderer/encode_census.rs,renderer/material_runner/surface.rs}`; compact hot-scene representation only if measured.
  - The instrument behind all of the below: the encode census, which had no reader outside the tests
    until 2026-12-23. `RIODE_TRACE_FRAME=1` now prints one `encode.census` line per frame — the pass
    split (`layer_passes`/`composite_passes`), the draw, merge, bind-group and instance-blocked
    counts, and the timings taken where the work happens
    (`renderer/scene/frame_setup.rs::trace_census`).
  - **Measured 2026-12-23** (`bench/material_density`, which exists for this audit): a disjoint grid
    of boxes — the planner's best case, one-pixel-padded bounds that never overlap — reports
    `frame.merged_draws` **0** and `frame.draw_calls` **N + 3** at every rung from 32 to 2 048, in
    both arms the two lanes could apply to. Nothing merges, ever. Which lane a box belongs to is
    worth stating once, because the two arms are not the same case: `plain` gives its box a `fill` and
    no `surface` chain at all, so it emits rect quads and belongs to the vertex-range merge, while
    `shader` puts one `Needs::NONE` pass in `surface` — exactly the instance lane's predicate. The mechanism was
    `command/batch/plan/key.rs::paint_key`, which hashed the five `Arc` **pointers** of a paint's
    pass lists: `Chain::collect` allocates a fresh `Arc` per element, so two boxes built from the
    same `fill=` in the same `for` loop had different keys, and a key is what a run groups on. The
    doc comment there already said a persistent cache "would need a content id instead" — the
    finding is that the *same* frame needs one, because every repeated component in every app
    allocates its paint per instance. `proportion` and `overload` report the same `N + k` shape,
    which is why the draw-call cost in `perf-work.md` measured 44 k → 142 k instructions per draw
    as the tree grew instead of staying flat.
  - **Fixed**: the lane keys on the *program* now. `material_pipeline::batched_surface_key` is the
    pipeline cache's own composition signature at the batched lane — pass code of both phases of the
    surface, the mask as code, the lane — so two boxes of one `fill=` share it however many times
    the paint was allocated, and the paint a batch stamps is the first member's while every element
    stages its own geometry and payload from its own box. `op_key` keeps the address key: there
    being too fine costs nothing and never changes a pixel. `plan/instance_tests.rs` pins both
    directions — alike paints plan to one op carrying both boxes, a pass whose body differs does not.
    The reading it owed is taken, and the answer corrected two things this file had written down.
    `material_density`, 2 048 boxes: `frame.draw_calls` **2051 → 4** in both arms, `frame.raster_ns`
    5.88 → 4.78 ms (`plain`) and 6.04 → 4.49 ms (`shader`), `frame.total_ns` 7.16 → 6.43 and 7.32 →
    5.86 ms, with `frame.triangles` identical at every rung and `frame.gpu_scene_ns` slightly *lower*
    (2 048 submissions are themselves work). The corrections: `fill=` is a stage in `surface`, so the
    `plain` arm is instanceable and was never a rect quad; and a batch needed four more fixes than
    the key — a `surface` chain of two fused passes was refused by a one-pass predicate, the rings
    were `UNIFORM`-only at birth, the slot array's `min_binding_size` named `ElementGeo` instead of
    the slot, and neither array could use a dynamic offset at all, so the base slot travels in a
    header. All four were unreachable while no batch had ever been drawn.
  - **And what the batching left behind**: with four draws the frame is still O(*elements*) in four
    places at ~0.4-0.8 µs each — scene build, plan, encode, and the ring reservation. **Split and
    measured 2026-12-24** (`material_density.scenario.plain`, 2 048 boxes, p50 of a 4.71 ms frame, 4
    draws, 4 planned ops, `frame.instance_blocked` 2 047): `frame.pre_encode_ns` **2.16 ms** — of
    which `frame.scene_build_ns` 0.82 and `frame.plan_ns` **1.22** (a traced run splits that again:
    the per-op loop 1.06, the run flush 0.21; `frame.upload_cpu_ns` is 0.001) — then
    `frame.encode_submit_cpu_ns` 1.06, `frame.compile_ns` 1.14, `frame.gpu_scene_ns` 0.17 and
    `frame.view_ns` 0.004. So the *plan* is the
    largest single term, at **0.5 µs per op**, and it is the one that has to stop being per-op: the
    measurement says the 2 051-op loop costs 1.06 ms to decide it cannot merge anything, against a
    GPU that draws the four survivors in 0.17 ms. `frame.plan_ns` is a real metric now, measured every
    frame in `renderer/scene.rs`, so a batching change is judged on it rather than on a trace.
    - **Two of that loop's costs were duplication, and are gone (2026-12-26).** It measured each op's
      boxes twice — once to prove the newcomer disjoint from the run, once to register it — and
      `RunIndex` tiled from the first draw, so a run of one member paid a cell computation and two
      hash inserts to narrow a candidate set of one. `op_boxes` writes the boxes into the loop's
      buffer and both halves read it, and the index scans instead of tiling while a run holds eight
      members or fewer. What is left is one bounds query, one key and one registration per op: the
      op count itself, which is what the next paragraph is about.
    - Read with it, on the other axis: **placement**. The same page is 2 050 chunk roots (every box
      clips), so `Partition::place` costs **0.42 ms a frame** — 207 ns per root — and `cull` 0.025.
      That is the retained partition's floor for a page of self-contained boxes, and the reason the
      material arm's compile (1.16 ms) is not the whole story: `compile.split` reports
      `place_ns=424 499` against `fresh_ns=18 520` with 2 049 chunks replayed. Three of those
      costs were copies of work already done and are fixed (a `compose` per *placement* to size a ring,
      sorting 140-byte items to order 16-byte keys, and six arrays plus a hundred-byte context move
      per root — the last one 2026-12-26); the rest is the op count itself, which
      `perf-work.md` now carries as "one op per element". This is the number that decides whether
    GPU-resident scene data is worth building: its value is measured by `frame.scene_ops` and
    `frame.plan_ns`, not by GPU time, which is 0.3 ms and idle.
  - **Checked, and the scissor rule is right as it stands.** The lane admits a surface only when its
    scissor is its own region or nothing, which reads like a rule that refuses clipped content. It
    does not: `material()` scissors a surface to `clip ∩ region`, so a box the ancestor clip does not
    cut has `scissor == region` exactly, and `scissor == region` is precisely the fact that says the
    batch may draw the whole quad. Every row inside a clipped list is therefore admitted already; what
    stays its own draw is the box an ancestor clip *straddles*, which is a minority at any moment and
    would need a scissor per element to fold. Measured by
    `instance_tests::a_box_straddling_its_clip_is_not_in_the_batch`, one probe in each direction.
  - **Measured, the other half**: `frame.gpu_scene_ns` never exceeds 0.33 ms on any rung of any arm
    while the frame reaches 7.7 ms, so at these counts the frame is CPU submission, not shading.
    A 64-iteration dependent fragment stage costs +0.06 ms of GPU at 32 boxes and +0.16 ms at 2 048,
    and no wall-clock difference outside noise in either case. Whatever the batching work buys, it
    buys it in `frame.draw_calls` and CPU instructions.
  - **What a draw costs on this CPU, which is the price the lane is worth**: `frame.raster_ns` goes
    2.67 → 5.79 ms between 1 024 and 2 048 boxes, so a draw costs about **2.6 µs of CPU** — against a
    GPU that submits all 2 051 of them in **0.19 ms**. At 2 048 boxes the frame is 8 ms and 5.8 ms of
    it is handing quads to the driver one at a time; an instanced lane turns those 2 048 draws into
    one and the GPU charge for doing so is nil. `frame.instance_blocked` reads **0** on every rung,
    which is the sharper finding: the planner is not refusing these draws, it never considers them,
    so the counter that was built to argue for the lane is reporting that the *key* never groups
    anything to begin with — which is what the fix above changes, and why this counter is the one to
    read after it.
  - Gate: before/after candidate counts, actual draw/pass counts, upload bytes and CPU/GPU timings on
    disjoint, overlapping and mixed-material scenes; retain image-equivalent painter order.

- [ ] 🔬 **Answer accessibility for an unmounted item [M]** — A windowed document exposes only what
  is mounted, so a screen reader sees "3 items" of a 412-item document. Choose between an
  app-supplied collection description read at the plane, an accessibility-only mount of a bounded
  neighbourhood, or declaring windowed collections out of scope; then state it in the contract.
  - Why: it is a correctness gap created by the performance work, not a missing nicety, and a `label`
    on the plane is not an answer to "3 of 412".
  - Where: `a11y/tree.rs`, the plane's context, `crates/riode/tests/` probes.
  - Likely files: `crates/core/riode-core/src/a11y/{tree.rs,mod.rs}`; new probes beside
    `crates/riode/tests/a11y_*`.
  - Gate: a probe walks the accessibility tree of a windowed document and reports the declared
    collection size, the mounted subset and the focus behaviour when the selection leaves the window.
  - Needs: `WorldWindow`.

- [ ] 🔬 **Project world rects for the three readers that assume window rects [M]** — A `node`'s
  absolute rect becomes a *world* rect. Paint and hit compose the camera already
  (`input/hit.rs:118,269-278`), but the accessibility rect projection (`a11y/tree.rs`), `popup`
  anchoring through `anchor=`/`within={Boundary}` (`dsl/popup.rs`) and the drag ghost under
  `use_drag_out` all read absolute rects as window rects.
  - Why: today a tooltip on a node inside a 200 % plane is wrong by the zoom factor, and it is the
    most likely user-visible defect this design creates.
  - Where: `a11y/tree.rs`, `dsl/popup.rs`, `dsl/element_ref.rs`, `input/selection.rs`.
  - Likely files: `crates/core/riode-core/src/{a11y/tree.rs,dsl/popup.rs,dsl/element_ref.rs,input/{selection.rs,hit.rs}}`.
  - Gate: a headless probe places a node at world 1e8 under a 2x camera and reads the popup anchor,
    the a11y rect and the drag ghost rect back in window coordinates, each within half a pixel.
  - Needs: `<plane>`.

## p3

- [ ] 🔬 **Evaluate hierarchical and semantic LOD [L]** — Compare per-item geometric simplification,
  subtree aggregation and app-supplied semantic proxies. Keep semantic omission opt-in; never silently
  remove text, controls or accessibility content. Include opacity, overdraw and transparent content
  in the visibility/error model.
  - Why: screen-space size can justify simpler representations, but overlap and transparency make
    element count or area alone an unsafe proxy for visual contribution.
  - Where: canvas representation contract, `scene/`, compile hierarchy, effect/layer passes and app
    configuration.
  - Likely files: `crates/core/riode-core/src/{scene/{chunk.rs,command.rs,scene.rs},pipeline/compile/hierarchy.rs}`; `crates/engines/riode-engine-wgpu/src/{renderer/scene_pass/,renderer/layers/}`; app-side proxy examples/tests.
  - Gate: workload establishes projected-error and overdraw thresholds, transition stability,
    accessibility behavior and memory/cost crossover versus full detail.
  - Needs: canvas contract, camera study and baseline.

- [ ] 🔬 **Evaluate tiled multiresolution caches and asynchronous refinement [L]** — Compare bounded
  world-space tiles, resolution pyramids, low-resolution fallback and background refinement with
  existing retained chunks/layers. Specify eviction and recovery when predictions miss or resources
  change.
  - Why: a single huge raster target is not viable for unbounded scenes, while tile pyramids can
    multiply memory and introduce seams, stale content and synchronization work.
  - Where: `scene/{scene_image,chunk}.rs`, wgpu `renderer/{layers,scene_build,scroll}.rs`,
    resource upload and frame backpressure.
  - Likely files: `crates/core/riode-core/src/scene/{scene_image.rs,chunk.rs,tiles.rs}`; `crates/engines/riode-engine-wgpu/src/{renderer/layers/{cache.rs,ensure.rs,retained.rs},renderer/scene_build/{cache_chunk.rs,damage.rs},renderer/scroll.rs,renderer/upload.rs}`; resource-budget tests.
  - Gate: large-document pan/zoom measurements report resident bytes, cache hit rate, refinement
    latency and visible fallback quality; verify damage, seams, invalidation and memory-pressure
    eviction against full redraw.
  - Needs: canvas contract, `render-architecture.md` resource budgets, cache/backpressure measurements
    and camera study.

- [!] 🔬 **Occlusion and GPU-driven rendering [XL] — dismissed 2026-12-16, the measurement answered
  it.** Deferred rather than deleted so the next reader does not propose it again: at 2 048 boxes the
  frame submits **four** draws and the scene pass is **0.17-0.33 ms** against a 4.7-8 ms frame, so a
  draw costs 0.19 ms of GPU on this adapter and the frame is CPU submission. Front-to-back coverage,
  compute visibility, persistent GPU scene buffers and indirect draws buy a component with thirty times
  the headroom. It becomes worth re-opening only if a workload shows `frame.gpu_scene_ns` approaching
  the frame budget — which no arm in the suite does.
  - Why it stays written down: it is the most plausible-sounding wrong answer for a large canvas, and a
    dismissed item with its number is cheaper than the argument.
