# Batching — how compiled draws become fewer GPU draws

What is left of the audit's rendering-scalability item (R22). The planner already reorders and merges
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

- [ ] ⚡ **An instance lane for material surfaces that share a program** — the common case: many boxes,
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
    drawing identical pixels for a single-surface scene. The instance lane must be opt-out-able per
    program so a pass that declares it cannot batch keeps today's behaviour.
  - Needs: a decision on where per-instance uniforms live (one storage buffer per draw range versus a
    ring), because it is the difference between a bounded allocation and a per-frame upload.

## p2

- [ ] ⚡ **Narrow the layer-chunk repaint** — a chunk containing a layer is replayed without a damage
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

- [ ] ⚡ **Keep a selected chunk's local geometry out of the replay copy** — `CachedChunk::append`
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
  - Needs: the same instance/placement decision the p1 item asks for. If the material lane lands with
    a per-instance transform, this falls out of it; if not, it is a second mechanism, and the two
    should not both exist.
