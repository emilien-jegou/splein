# Batching — how compiled draws become fewer GPU draws

What is left of the audit's rendering review — R22 and R23. R24's layer-chunk repaint, R25's
per-frame shape hash and R26's quadratic disjoint-run check all landed, so they are not here. The planner already reorders and merges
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

Both are priority 1: the instance lane is the capability the audit called P1 for scalability, and
R23 is the same class of cost one layer down — neither is worth deferring behind a feature that will
only add draws.

- [ ] ⚡ [adversarial/R22] **An instance lane for material surfaces that share a program** — the common case: many boxes,
      one compiled program, different uniforms. Give the material path a compact per-instance record
      (transform, box, radius, fill/uniform block) and let the planner batch `SurfaceDirect` draws
      whose program, target, blend mode and clip are identical and whose bounds are disjoint — the same
      disjointness proof the primitive runs already carry. Chain/composed material stays on the
      per-element path.
  - Why: without it, scalability is bounded by draw calls where the scene has many similar surfaces —
    the ordinary UI case — even though every box shares a pipeline. This is a capability gap, not a
    measured frame-time regression; the audit says so and no measurement in this tree contradicts it.
  - Where: `crates/engines/riode-engine-wgpu/src/command/batch/plan.rs` (a new mergeable kind),
    `command/batch/plan/run.rs` (`same_kind`/`try_merge`), `renderer/material_runner/surface.rs` (an
    instance entry point beside the per-element one), `command/sink.rs` (what `SurfaceDirect` carries).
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


- [ ] ⚡ [adversarial/R23] **Keep a selected chunk's local geometry out of the replay copy** — `CachedChunk::append`
      reapplies a translation into fresh vertex vectors and `replay` rebases the ops, so a cache hit
      still costs CPU proportional to the chunk's vertices (`renderer/cache.rs`,
      `renderer/scene_build.rs`). The half that landed is the mirror: an unchanged buffer is now one
      diff and no copy (`buffers/dirty.rs::nothing_to_write`). What remains is placement as draw data
      — a stable vertex range plus a per-chunk transform — with the current full rebuild kept as the
      reference path.
  - Why: a high chunk-cache hit rate is not evidence of a cheap frame while every hit re-copies its
    vertices. This is the scroll/animate case, which is most frames.
  - Where: `crates/engines/riode-engine-wgpu/src/cache.rs`, `renderer/scene_build.rs`,
    `renderer/buffers/`.
  - Gate: a probe asserting a translated replay writes no new vertices and no buffer bytes, plus the
    existing frame comparisons still producing identical pixels.
  - Baseline measured 2026-12-10 (`tests/chunk_translation_scale.rs`, temporary prints, since removed).
    A translated replay of a one-box chunk: 6 rect vertices, 144 B uploaded, 2 ops. The same chunk
    idle, under full damage: 6 vertices, 128 B, 2 ops. **And with 64 boxes: 6 rect vertices, 144 B
    uploaded — but 65 ops.** That last number is the finding: the surface path is not rect vertices,
    so the counters this renderer publishes (`rect_vertices`, `uploaded_bytes`) do not see a chunk's
    surface geometry at all, and the cost R23 is about — re-emitting a chunk's ops and their vertices
    on every replay — has *no instrument*. It has to be measured the way the glyph stack was: a
    counter for what a replay re-emits, before any of the placement work is worth starting. The scene
    helper now takes a box count (`scene_with`), so that measurement is one line away.
  - Needs: the p1 decision, already taken — an instance record carries the element's placement, so a
    replay that only translated a chunk becomes a translation carried in instance data rather than in
    rewritten vertices. If the material lane lands first, this falls out of it; if not, it is a second
    mechanism and the two should not both exist.
