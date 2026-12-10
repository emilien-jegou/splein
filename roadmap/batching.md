# Batching — how compiled draws become fewer GPU draws

What is left of the audit's rendering review — R22, R23 and R24. R25's per-frame shape hash and R26's
quadratic disjoint-run check both landed, so they are not here. The planner already reorders and merges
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

All three are priority 1. The instance lane is the capability the audit called P1 for scalability;
the other two are the same class of cost one layer down, and neither is worth deferring behind a
feature that will only add draws.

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

## Decisions that bind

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


- [ ] ⚡ [adversarial/R24] **Narrow the layer-chunk repaint** — a chunk containing a layer is replayed without a damage
      scissor and damage is expanded to the whole affected chunk (`renderer/scene_build/damage.rs`), so
      a small change near an effect charges the enclosing chunk's repaint footprint. The audit's own
      instruction is to keep the whole-chunk fallback until narrower rendering has a correctness
      proof, so this item is the proof first: name the sampled inputs and the output rect per effect,
      and let damage intersect the output rect instead of the chunk.
  - Why: an effect (shadow, blur, material field) makes everything around it expensive to change, in a
    frame budget where the effect itself is a fixed cost.
  - Where: `renderer/scene_build/damage.rs` (scissor per chunk), `renderer/graph/plan.rs` (effect
    inputs/outputs), `pipeline/compile/hierarchy.rs` (why `after_children` can force a layer).
  - Gate: a probe asserting that a damage rect inside one effect's output does not select a sibling
    chunk, plus a differential frame test — the narrowed pass and the whole-chunk fallback must agree
    pixel for pixel on the same scene.
  - Needs: the correctness argument, written down before the code. If it cannot be made, the item is
    deleted rather than left deferred: the fallback is the safe answer, not a compromise.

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
  - Baseline measured 2026-12-10 (`tests/chunk_translation_scale.rs`, temporary print, since removed):
    a translated replay of a one-box chunk emits 6 rect vertices and uploads 144 B, against 6 vertices
    and 128 B for an idle full-damage frame of the same chunk. So a cache hit still re-emits its
    geometry into a fresh batch — the premise holds — but a one-box chunk cannot show the cost
    *scaling*, which is the part that matters for the scroll case. The first step for this item is a
    many-box chunk in the same probe, so the number it drives to zero is proportional rather than six.
  - Needs: the p1 decision, already taken — an instance record carries the element's placement, so a
    replay that only translated a chunk becomes a translation carried in instance data rather than in
    rewritten vertices. If the material lane lands first, this falls out of it; if not, it is a second
    mechanism and the two should not both exist.
