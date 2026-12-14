# Shared rendering architecture

Define the contracts shared by spatial scalability (`canvas.md`) and temporal scalability
(`perf-work.md`). This is renderer-owned publication, not a proposal to make the reactive runtime
thread-safe or to replace `TreeArena`. Spatial items, frame scheduling and representations must use
the same generation, damage and resource-lifetime rules.
Likely-file lists below are inspection targets and probable edit sites, not a promise that every named
file changes; new protocol code and tests may be added beside the current seam.

Complexity estimates include correctness work: **S** bounded subsystem, **M** existing seams across
modules, **L** cross-crate/ownership changes, **XL** new cross-platform architecture.

## p1

- [ ] 🔬 **Define renderer scene publication and acknowledgment [L]** — Compare complete immutable
  snapshots, incremental transactions and persistent versioned renderer scenes. Specify base/target
  generation, publication, renderer acknowledgment, rejection/recovery and resource lifetime. A
  latest-wins mailbox may replace complete snapshots, but may not drop deltas whose successors depend
  on them; the renderer must merge them or reconstruct from its acknowledged generation.
  - Why: background renderer work needs a narrow ownership boundary without exposing reactive state,
    arbitrary callbacks or the whole logical tree.
  - Where: `crates/core/riode-core/src/scene/{scene,chunk,command}.rs`,
    `runtime/engine/presentation.rs`, wgpu `backend.rs` and `renderer/`.
  - Likely files: `crates/core/riode-core/src/{scene/{scene.rs,chunk.rs,command.rs},runtime/engine/{presentation.rs,frame.rs},app/runner/backend.rs}`; `crates/engines/riode-engine-wgpu/src/{backend.rs,renderer/scene.rs,renderer/scene/encode.rs}`; protocol tests beside `scene_transaction_tests.rs`.
  - Gate: a written protocol and prototype cover skipped, reordered, duplicate, rejected and stale
    publications; no unbounded queue, lost final state or resource freed before GPU use completes.
  - Needs: `perf-work.md` ownership audit and both roadmaps' baseline workloads.

- [ ] 🔬 **Define content, damage and display generations [M]** — Distinguish application state,
  published scene, renderer-applied scene, retained-content baseline and successfully displayed
  generation. State exactly which generation damage is relative to, when scroll shifts/resources
  advance retained content, and what failed acquisition, deferred rendering, resize or device loss
  leaves valid.
  - Why: these generations may diverge; neither the newest submitted scene nor a failed surface
    acquisition proves that cached pixels match what is displayed.
  - Where: `runtime/engine/presentation.rs`, `scene/`, wgpu `renderer/{presenting,scroll,scene}`,
    `renderer/scene_build/damage.rs`.
  - Likely files: `crates/core/riode-core/src/{runtime/engine/{presentation.rs,frame.rs,presentation_tests.rs},scene/{scene.rs,chunk.rs},pipeline/damage.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/{presenting.rs,scroll.rs,scene.rs,scene_build/damage.rs}`.
  - Gate: transition table and generation assertions cover present/defer/failure, resize, skipped
    publications, resource updates and recovery; define conservative full-repaint fallback.
  - Needs: scene publication contract; consolidates `perf-work.md`'s skipped-snapshot damage item.

- [ ] 📊 **Build differential-render correctness probes [M]** — Compare optimized output with a slow
  full-render reference after generated scene mutations. Begin with exact cases (damage, culling,
  batching, transforms, cache invalidation and eviction); allow tolerance only where a representation
  declares an approximation bound.
  - Why: the optimizations share damage, ordering and lifetime assumptions; isolated unit tests can
    miss interactions between them.
  - Where: wgpu renderer probes/tests, `crates/bench/riode-bench/`, scene and damage test support.
  - Likely files: `crates/engines/riode-engine-wgpu/tests/virtual_raster_probe.rs`; `crates/engines/riode-engine-wgpu/src/renderer/{scene/tests.rs,scene_build/damage_tests.rs,layers/cache/tests.rs}`; `crates/core/riode-core/src/{scene/chunk_tests.rs,pipeline/compile/scene_transaction_tests.rs}`; new differential/property test support.
  - Gate: deterministic and property-generated sequences compare pixels or declared error bounds,
    including overlap, clips, effects, resize, skipped generations and failed presents.
  - Needs: content-generation semantics.

## p2

- [ ] 🔬 **Establish unified CPU/GPU resource budgets [L]** — Account separately for CPU preparation
  jobs, upload bytes, in-flight submissions, render targets, cache residency and resources retained
  by unfinished GPU work. Define admission, fallback, eviction and deferred destruction; measure
  regeneration cost, expected reuse and visibility before admitting raster caches.
  - Why: per-cache limits do not bound total residency, and evicting an in-flight resource or required
    interaction content can break correctness or stall presentation.
  - Where: wgpu `context.rs`, `renderer/{buffers,upload,layers,gpu_time}.rs`, material/glyph/image
    caches, `perf-work.md` backpressure and `canvas.md` raster-cache work.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{context.rs,renderer/{buffers.rs,upload.rs,gpu_time.rs,layers/{ensure.rs,retained.rs,cache.rs}},material_pipeline/lru.rs,command/text/residency.rs}`; `crates/core/riode-core/src/runtime/diagnostics.rs`; cache eviction/lifetime tests.
  - Gate: memory-pressure and overload tests demonstrate bounded accounting, safe in-flight lifetime,
    cache admission/eviction behavior and final-frame correctness on supported backends.
  - Needs: publication acknowledgment and backpressure measurements.

- [ ] 🔬 **Define interaction consistency across visual generations [L]** — Choose and document
  whether pointer hit testing follows latest logical state, renderer-acknowledged geometry, or the
  last displayed generation. Specify exceptions for pointer capture, focus, accessibility, removed
  items and interaction-critical updates.
  - Why: asynchronously published or late-latched visuals can otherwise be clickable somewhere
    different from what is shown.
  - Where: `crates/core/riode-core/src/input/{hit,router}.rs`, runtime generation publication,
    canvas spatial index and accessibility tree.
  - Likely files: `crates/core/riode-core/src/{input/{hit.rs,router.rs,hit_tests.rs},runtime/engine/{input.rs,presentation.rs},a11y/{tree.rs,bridge.rs},scene/chunk_index.rs}`; generation-interleaving input tests.
  - Gate: tests interleave input with publish/acknowledge/present/remove and prove the selected policy
    for z-order, capture, focus and stale geometry.
  - Needs: publication and content/display generation contracts.

## p3

- [ ] 🔬 **Define cost-constrained representation selection [L]** — Compare analytic geometry,
  tessellated geometry, instances, raster/tiled surfaces and app-provided semantic proxies using
  preparation/GPU cost, resident bytes, projected error, transition cost and semantic permission.
  Include hysteresis and minimum residency; do not infer semantic equivalence from geometry error.
  - Why: LOD, caching and adaptive quality otherwise make incompatible local decisions or oscillate
    under small camera/budget changes.
  - Where: canvas representation contract, scene and wgpu material/effect/layer paths.
  - Likely files: `crates/core/riode-core/src/scene/{scene.rs,chunk.rs,command.rs}`; `crates/engines/riode-engine-wgpu/src/{renderer/scene.rs,renderer/scene_build.rs,renderer/layers/cache.rs,renderer/scene_pass/layer_ops/spec.rs}`; representation-policy tests.
  - Gate: workload demonstrates stable selection and fallback under zoom, cache pressure and changing
    budgets; exact content remains exact unless the app opts into a proxy.
  - Needs: canvas baseline, resource budgets and screen-space error study.

- [ ] 🔬 **Evaluate update-frequency LOD without dropping logical updates [M]** — Separate event/state
  processing from visual refresh cadence for hidden, offscreen, distant and active content.
  Interaction-critical visuals remain responsive; background visual work may be sampled or suspended
  only under an explicit policy.
  - Why: lower visual refresh can reduce overload, but must not suppress application transitions,
    accessibility state or required timers.
  - Where: runner pacing, reactive task application, canvas visibility/importance and representation
    scheduling.
  - Likely files: `crates/core/riode-core/src/{app/runner/{pacing.rs,slot.rs,frame_flow.rs},reactive/task.rs,runtime/scheduler.rs}`; canvas visibility/provider implementation and update-cadence tests.
  - Gate: replay all logical updates while varying visual cadence; verify bounded latency for active
    interactions, eventual convergence and no lost state on re-entry.
  - Needs: resource budgets, priority/deadline scheduling and interaction consistency.
