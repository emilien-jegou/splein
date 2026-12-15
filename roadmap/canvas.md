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

- [ ] 🔬 **Specify the canvas capability boundary [M]** — Compare a shipped canvas container against
  composition from `Arranger`, `ScrollWindow`, and custom primitives. Decide what the framework owns
  (world bounds, camera, queries, pointer/accessibility integration) versus what apps provide
  (items, semantic detail, data loading). Distinguish data virtualization (load), tree virtualization
  (mount) and render virtualization (represent); experimentally compare an app-owned spatial item
  provider with framework-owned collections, without settling public API before ownership, focus and
  accessibility contracts. Do not duplicate existing two-axis track windowing.
  - Why: the demo's `TileCanvas` is app-composed from scroll/window primitives, while a custom leaf
    cannot lay out accessible interactive children; a general-purpose capability needs to close that
    gap without becoming a second widget toolkit.
  - Where: `crates/core/riode-core/src/foundation/arranger.rs`, `tree/`, `input/`,
    `crates/primitives/src/scroll/window/`, `examples/scroll_demo/windowed.rs`,
    `crates/riode/tests/custom_leaf_probe.rs`.
  - Likely files: `crates/core/riode-core/src/{foundation/arranger.rs,tree/kind.rs,input/hit.rs,a11y/tree.rs}`; `crates/primitives/src/scroll/window/{mod.rs,segment.rs}`; `examples/scroll_demo/{windowed.rs,tiles.rs}`; `crates/riode/tests/custom_leaf_probe.rs`.
  - Gate: a written contract covers item identity/lifetime, world coordinates, child layout, hit
    order, clipping, accessibility, virtualization and app ownership; prototype against the baseline.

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

- [ ] 🔬 **Bound world-coordinate precision [M]** — Set coordinate magnitude, zoom and subpixel
  accuracy requirements before choosing `f32`/`f64` world bounds or index keys. Compare camera-relative
  coordinates, origin rebasing and hierarchical local spaces, including conversion to GPU `f32`.
  - Why: `f32` spacing grows with coordinate magnitude; large world coordinates can no longer express
    adjacent positions at the desired screen-space precision.
  - Where: `foundation/geometry.rs`, `tree/pose.rs`, canvas bounds/index, `scene/chunk.rs`,
    `scene/snap.rs` and wgpu transform uniforms.
  - Likely files: `crates/core/riode-core/src/{foundation/{geometry.rs,transform.rs},tree/{pose.rs,bounds.rs},scene/{chunk.rs,snap.rs}}`; `crates/engines/riode-engine-wgpu/src/renderer/buffers/uniforms.rs`; numeric tests beside `geometry.rs`/`transform.rs`.
  - Gate: numeric tests span specified world extents, zoom and DPR and bound world-to-screen error,
    stable indexing and camera movement without mass reindexing.
  - Needs: canvas coordinate contract and camera study.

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

- [ ] 🔬 **Gate occlusion and GPU-driven rendering on measured need [XL]** — Determine whether
  front-to-back coverage, compute visibility/LOD, persistent GPU scene buffers or indirect draws
  address a measured bottleneck that CPU spatial queries and existing batching cannot.
  - Why: blending, painter order, clip/effect dependencies and GPU synchronization can make these
    approaches more expensive or less correct than the current renderer.
  - Where: wgpu renderer, scene representation and backend capability negotiation.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{context.rs,options.rs,renderer/scene.rs,renderer/scene/encode.rs,renderer/scene_build.rs}`; `crates/core/riode-core/src/scene/{command.rs,chunk.rs}`; adapter-specific probe/tests.
  - Gate: a device-capability spike compares CPU/GPU cost, synchronization, memory, ordering and
    fallback behavior on target adapters; do not adopt without a repeatable win over simpler paths.
  - Needs: baselines and spatial/batching evaluations.
