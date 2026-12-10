# Batching — how compiled draws become fewer GPU draws

What is left of the audit's rendering review is R22. R23's cached-chunk replay was **refuted by
measurement 2026-12-10**, and R24's layer-chunk repaint, R25's per-frame shape hash and R26's
quadratic disjoint-run check all landed, so they are not here. The planner already reorders and merges
the four primitive kinds — base quads, glyphs, paths, images — and that half landed with the run index
(`command/batch/plan.rs`, `plan/run_index.rs`). What has never had a batching path is the ordinary
**material surface**: every tinted, rounded, shadowed or otherwise composed box.

**Observed design:** a material surface enters the sink as `Op::SurfaceDirect` and an overlay as
`Op::Chain` (`command/sink.rs`). The planner's `same_kind` admits neither (`plan/run.rs`), and the
executor stages geometry and uniforms per element and issues one composed group
(`renderer/material_runner/surface.rs`). So a thousand same-program boxes are a thousand draws: the
pipeline cache saving nothing on the draw-call side, and intra-element shader fusion not helping,
because fusion happens *inside* one element's chain.

## p1

**R24 is fixed 2026-12-10.** A chunk holding a layer used to be repainted whole, unclipped, whatever
that layer read, and its damage widened to the chunk's bounds. It is now clipped when every layer in
it is *fragment-local* (`renderer/scene_build/damage.rs::reads_beyond_its_output`): no pass needs its
own content or a capture, no pass samples at a distance, and the layer is not materialised at another
resolution. A chunk holding a layer that reads beyond its output keeps the whole-chunk fallback and
the widening, and that half is a *decision with an argument* rather than a deferral — see
"Decisions that bind" below.

The saving is not a pixel difference (both arms are correct, which is why the differential probe
asserts agreement rather than a win); it is that the frame stops touching what the damage does not
reach. `tests/repaint_layers.rs` now measures it: a narrow damage rect on a two-card chunk culls the
card that cannot reach it, and the frame still matches a full redraw pixel for pixel. The first
draft of the predicate inferred "reads only its own fragment" from "declares no sampling inset", and
`tests/layer_body_complete.rs` — an existing probe — caught it on the first run: a pass can read its
content eight pixels away and declare nothing. The predicate reads `Needs` instead of a declared
distance, because `Needs` is a fact a pass cannot express by omission.

What is left is priority 1: the instance lane is the capability the audit called P1 for scalability,
and it is the last rendering item the review opened. R23 was the same class of cost one layer down,
and measuring it is what showed there was nothing there (below).

**R23 is refuted 2026-12-10**, and the counter is what refuted it. The item claimed that a high
chunk-cache hit rate is not evidence of a cheap frame while every hit re-copies its vertices, and that
the copy is the scroll/animate case's cost. `replay_ops`/`replay_vertices` now count what a replay
actually re-emits, and the answer is that the copy is small to absent:

| case | replayed ops | replayed vertices | uploaded |
| :-- | --: | --: | --: |
| 64 material surfaces in one moved chunk | 64 | **0** | 144 B (unchanged) |
| 64 triangles in one moved chunk | 1 | 192 | 4 736 B |
| the baseline workload, per frame | 21 | **56** | — |

Two facts make the item empty. A **material surface carries no vertices at all** — it is stamped from
per-element uniforms, so a replay re-emits its op and copies nothing, and the surface-heavy chunk is
the one that dominates op count. And on the tree's own workload a frame that hit the cache 12 times
re-emitted 56 vertices: under 2 KB of memcpy, in a frame measured in milliseconds. Everything the item
proposed (a stable vertex range plus a per-chunk transform) would drive that to zero, which is why it
was worth asking; the number says there is nothing on the other side of the work.

What would reopen it is a workload the suite does not have: a chunk of thousands of glyphs scrolled
every frame, where the vertices are 92 KB rather than 2 KB. `replay_vertices` is now printed per frame
by `tests/workload/report.rs`, so such a scene says so in one line instead of in an argument.

- [ ] ⚡ [adversarial/R22] **An instance lane for material surfaces that share a program** — the item
      keeps its goal: many boxes, one program, one draw. What changed on 2026-12-12 is the plan and the
      gate, because the version this file carried was two problems wearing one title.
  - **Dropped: the planner-only "step 1".** Grouping N surfaces into one op while the executor still
    loops `draw_bundle` N times changes nothing the GPU sees — same draws, same uniforms, one less op
    struct — and it is not a prerequisite for the lane, which can carry placements itself. It was
    overhead dressed as progress; it is out.
  - **Modified: the gate.** "The smoke path draws identical pixels" needs a device, and no session in
    this tree can run one, so the gate as written could never be met by anybody. Three replacements,
    each decisive without a GPU: the planner probe (N boxes of one program plan to **one** op carrying
    N instance records); a **naga parse + validation** of the generated shader source, which is the
    actual risk of the change (`wgpu` already carries naga as a dependency, and the composed program is
    text built from the pass body); and the A09 source digest, which is what refuses a stale dylib that
    disagrees about the new instance layout. Pixel equality is then the honest statement "the draw the
    executor issues is the same draw, N times, with the same uniform values" — assertable from the
    instance records themselves.
  - **What it touches, found by reading rather than guessing**: `Op::SurfaceDirect`'s shape and every
    match on it — `command/batch/plan/{key,bounds,copy,run}.rs`, `command/sink.rs` (one producer),
    `cache/ops.rs` (rewrite and identity), `renderer/scene_pass/mod.rs` (write-capture, scissor,
    dispatch); then `material_runner` (a per-instance record and a bind group that indexes it) and the
    composed-program preamble (`@builtin(instance_index)`). The material runner's contract is the real
    work: today one `BundleDraw` is one uniform slot (`material_runner/effect.rs:32`), and an instance
    lane replaces that with a buffer.
  - Source: `adversarial.md` R22. Priority 1.
  - Gate: a probe that compiles N boxes sharing one program and asserts the planned op stream holds
    one `SurfaceDirect` with N instances rather than N ops; plus the existing renderer smoke path still
    drawing identical pixels for a single-surface scene.
  - **The counter landed 2026-12-10** (`encode_census::instance_blocked`, probed by
    `command/batch/plan/instance_tests.rs`), and it changed what this item is. The planner could never
    even *consider* two boxes as one program: `material()` derives a surface's scissor from its own
    region, so the scissor is part of `op_key` and four boxes of one paint carry four keys. Measured
    on a planner probe: 4 boxes of one program plan to **4 draws, 0 merged, 3 counted as
    instance-blocked** — three draws a lane would have issued once. The counter keys on the paint
    (program + payload) with the placement dropped, and refuses the pairs a single draw cannot hold:
    a scissor tighter than the box (an ancestor clip), or a pass whose `needs()` is anything but
    `NONE`. Two paints *built alike* also read zero, because program identity is the shared pass
    list's address — so the lane's win is bounded by how many surfaces clone one paint, and the
    census now says that per frame instead of us guessing.
  - **The op shape landed 2026-12-10**, and it is the half the dropped step was not. A
    `SurfaceDirect` op now *is* a placement plus, when the planner grouped, the placements it carries
    (`command::Placement`, `Op::placements`): one iterator over "my box, then the batch" so no reader
    can be written against one shape and silently skip the other. The planner fills it in `flush_run`,
    where the run proof already is: a member whose `instance_lane` key was claimed earlier in the same
    run is folded into that op instead of being emitted, and the op's own scissor is dropped to `None`
    because `instance_lane` only admits a scissor that was its own box or nothing — a no-op for one box
    and a clip on every other member's for the rest. The bounds, the capture write, the ring budget and
    a translated replay all read the batch, so a grouped chunk replays every box where the translation
    says instead of one. `draw_bundle` loops `Op::placements` in the runner, so **the GPU still sees
    one draw per box**: this is the op the lane consumes, not the lane. Probed by
    `plan/instance_tests.rs`: four boxes of one program plan to **one op carrying four**, an
    overlapping pair stays two, a tighter ancestor clip stays out, and a content-reading pass stays
    out. What R22 still owes is the runner: the ring slots exist and are already contiguous per
    instance, but nothing indexes them from WGSL yet.
  - **The shader half landed 2026-12-10.** `Lane` is the parameter the composition now takes: `One`
    keeps the geometry and payload as dynamic-offset uniforms, `Instances { stride }` makes both blocks
    *arrays of ring slots* and lets `@builtin(instance_index)` be the address. The ring is already what
    makes that cheap — a batch's slots are consecutive and 256-byte aligned, so staging N elements is
    one contiguous write per block and the array's element stride is the ring's own. Three details the
    shader had to get right, and the reason this half is worth having on its own: `instance_index` is a
    *vertex* builtin, so the fragment stage learns its slot through a flat varying instead of a builtin
    it cannot read; every pass call reads its parameters through `param(i)` rather than
    `uniforms.data[i]`, so the two lanes reach the payload through one name and no pass body learned
    about instancing; and `geo` becomes a private variable the two stages fill from their slot, which is
    what keeps every pass body and every helper written against the single-element module. Gated by
    `composition/lane_naga_tests.rs`: the batched module for the tree's card paint **parses and
    validates with naga**, as does one with no payload at all, and the probe pins the storage arrays,
    the flat varying and the absence of the per-draw uniform block. `compose_group` keeps its signature
    and answers `Lane::One`, so nothing that draws one element pays for this.
  - **What is left is the executor half**, and it is the smaller one now: `draw_phase` has to hand the
    placements to the runner instead of looping them (`renderer/scene_pass/chain.rs`), `draw_surface`
    has to stage N consecutive geo and uniform slots and issue `pass.draw(0..SURFACE_VERTICES, 0..n)`,
    and the pipeline cache needs the lane in its key — a batched module is a different module for the
    same paint, and a cache that cannot tell them apart hands a draw the wrong layout.
  - **What the lane actually costs, in this tree:** geo and uniforms both reach the shader as
    *per-draw dynamic offsets* (`renderer/buffers/uniforms.rs::alloc_geo_offset`,
    `alloc_uniform_offset`), one 256-byte geo slot and one callee-sized uniform slot per draw. An
    instance record therefore has to be readable per instance *by the shader*, which means either a
    vertex-step buffer or a `@builtin(instance_index)` read of a storage buffer — a change to the
    composed prelude every module is written against, not a change to the planner. So this item is
    the same session as A12 (the paint ABI) and not a separate one, and the counter above is its
    acceptance number.

## Decisions that bind

**A layer may be clipped only if it is fragment-local.** Written before the code, then corrected by
the code's first test run. A clipped repaint has to answer three questions for every fragment the
composite writes: it writes the same fragments (true by construction — same clip as a full redraw);
each sampled texel holds what a full redraw would have put there (true iff the composite never
samples outside the clip); and the frame's erase covers every fragment the replay blends into (true
iff the repainted set is inside `damage`, which is what the scissor gives and the whole-chunk arm
buys with its expansion). Only the second question depends on the paint, and it fails four ways: a
content read (`Needs::content`), a capture read (`reads_backdrop`), a declared inward reach, or a
resolution other than the frame's (whose reconstruction tap reads neighbouring texels with no pass
declaring anything). All four are read off the bundle (`LayerPaint::reads_content`,
`reads_backdrop`, `sampling_insets`, `declares_resolution`).

The rejected alternative was the obvious one: widen the repaint to the layer's box, or to the box
grown by its declared sampling reach, and clip that. It is exactly what an earlier attempt did, and
it broke every demo, because the box being repainted is not the box being *read* — a kernel taps
past it, and the band that reads across the new edge gets a partial intermediate. Nothing in this
item narrows a read; it only narrows a read that never left. A *reading* effect therefore keeps the
whole-chunk fallback and the damage widening for good, and that is the answer rather than a
compromise: an effect's cost per change is whole-chunk because its read is.

**Instanceability is inferred, not declared.** A `Pass` gains no method for it. The facts the planner
needs are already on the trait and already structural: the compiled body (`body()`, a `&'static str`,
so identical text is identical program), the payload size (`param_lanes()`, which is what an instance
record's parameter block is), `blend_mode()`, `space()`, and `needs()` — and `Needs` is the *whole*
vocabulary a pass has for sampling, because everything else it reads is numbers. So the predicate is:
same structural program key, a single-pass chain (no intra-element fusion to undo), `needs() ==
Needs::NONE` (nothing shared, so nothing per-element needs its own target), and bounds disjoint by the
run proof the planner already carries.

The two alternatives were rejected on the tree's own grounds rather than on taste:

- `fn instanceable(&self) -> bool` on `Pass` — a second source of truth for something derivable, and a
  lie an author can tell by mistake, whose failure mode is wrong pixels. This codebase already refuses
  that shape elsewhere (`disabled()`/`selected()` are folded into the accessibility record rather than
  declared twice, `revision()` is a door a pass populates only when it has state).
- `fn instance_layout(&self) -> Option<InstanceLayout>` — the block layout is `param_lanes()` and the
  lane order `params()` already fixes; a separate value would restate both.

If a shipped pass turns out to defeat the predicate, the fix is a flag on `Needs` — the existing "what
I read" vocabulary — not a new method. Nothing gets declared speculatively: the trait today has no
instancing word, and it keeps none until a pass proves it must.

The spelling does not change, and the frame does. Two blocks, identical on purpose:

  ```rust
  // before — every material surface is one draw, and a pass says only what it paints
  impl Pass for Tint {
      fn body(&self) -> &'static str { TINT_WGSL }
      fn param_lanes(&self) -> usize { 4 }
      fn params(&self, geo: &Geo, lanes: &mut [f32]) { /* … */ }
  }

  // after — the same four answers; the planner derives "these N elements are one instanced draw"
  // from them, so the author writes nothing new and cannot get it wrong
  impl Pass for Tint {
      fn body(&self) -> &'static str { TINT_WGSL }
      fn param_lanes(&self) -> usize { 4 }
      fn params(&self, geo: &Geo, lanes: &mut [f32]) { /* … */ }
  }
  ```

**Instance records ride the existing uniform ring.** One write of the planned batch's records per
frame, into a slice of the ring `renderer/buffers/uniforms.rs` already owns, rather than a storage
buffer per draw range. The ring was measured on this tree (2026-12-14: one write per ring beat one
call per slot 230 µs → 65 µs a frame), and a planned batch is exactly one contiguous write; a per-range
buffer would add an allocator and a fragmentation question to buy nothing the ring does not already do.
