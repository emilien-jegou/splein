# Frame performance and responsiveness

Investigate responsiveness under load before changing the architecture. Priorities are local to this
feature; AppKit parity is not assumed. Preserve meaningful state transitions while allowing obsolete
visual representations to be skipped.

Shared publication, generation, resource-budget and differential-correctness contracts live in
`render-architecture.md`; spatial workload and representation work lives in `canvas.md`.

Complexity estimates include correctness work: **S** bounded subsystem, **M** existing seams across
modules, **L** cross-crate/ownership changes, **XL** new cross-platform architecture.

## p1

- [ ] 🐛 **Prove unavailable-surface retry [S]** — The no-formats branch in `WgpuBackend::present`
  now returns `Deferred` instead of reporting a false presentation. Pin that outcome and the runner's
  redraw scheduling through the unavailable→available surface lifecycle.
  - Why: an unpresented frame must not count as displayed or depend on an unrelated future redraw.
  - Where: `crates/engines/riode-engine-wgpu/src/backend.rs`, `renderer/presenting.rs`,
    `crates/core/riode-core/src/app/runner/{frame_flow,slot}.rs`.
  - Likely files: `crates/engines/riode-engine-wgpu/src/backend.rs`; `crates/core/riode-core/src/app/runner/{frame_flow,host_fake_tests}.rs`.
  - Gate: a backend/host regression test simulates unavailable formats followed by a mapped surface;
    the first attempt defers and schedules a retry, then exactly one successful presentation is recorded.

- [ ] 📊 **Instrument CPU frame operations [M]** — Measure swapchain acquisition wait, pipeline compile
  duration and synchronous fallback count/reason, command encoding and CPU queue submission time.
  - Why: total frame time cannot distinguish computation from driver waiting.
  - Where: `renderer/presenting.rs` (`acquire`), `renderer/scene.rs` (`encode_submit_cpu_ns`),
    `material_pipeline/{lookup,prewarm}.rs` and bench metric registration/reporting. Scene timing
    already combines encode and submit; split only if the question needs it.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{renderer/presenting.rs,renderer/scene.rs,material_pipeline/lookup.rs,material_pipeline/prewarm.rs}`; `crates/bench/riode-bench/src/{config,recorder,report}.rs`.
  - Gate: controlled probes exercise each operation, with frame/surface attribution and missing samples
    distinguished from zero.

- [ ] 📊 **Measure GPU execution and synchronization [M]** — Extend existing timestamp queries to relevant
  passes and investigate CPU waits and GPU dependency/idle time; report unsupported measurements.
  - Why: CPU submit time does not measure GPU execution or GPU waiting.
  - Where: `renderer/gpu_time.rs`, `renderer/scene/encode.rs`, pass encoders and
    `runtime/diagnostics.rs`; `GpuPassTimes` already reports delayed per-phase timestamps.
  - Likely files: `crates/engines/riode-engine-wgpu/src/renderer/{gpu_time.rs,scene/encode.rs,scene_pass/mod.rs,scene_pass/chain_pass.rs}`; `crates/core/riode-core/src/runtime/diagnostics.rs`; `crates/bench/riode-bench/src/recorder.rs`.
  - Gate: known GPU workloads yield asynchronous samples without same-frame blocking readback, with
    capability and instrumentation overhead reported.

- [ ] 📊 **Measure input and presentation latency [L]** — Correlate input, frame generation, submission and
  actual presentation using platform feedback where available.
  - Why: a `present` call is not a displayed frame.
  - Where: `app/runner/{slot,pacing}.rs`, `runtime/frame_trace.rs`, `renderer/presenting.rs`,
    platform surface/event adapters and bench recorder. Platform presentation feedback is the main
    uncertainty, not timestamp arithmetic.
  - Likely files: `crates/core/riode-core/src/{app/runner/{slot,pacing,frame_flow}.rs,runtime/frame_trace.rs}`; `crates/engines/riode-engine-wgpu/src/{backend.rs,renderer/presenting.rs}`; `crates/platforms/riode-platform-wayland/src/{handlers.rs,redraw.rs}`; `crates/bench/riode-bench/src/recorder.rs`.
  - Gate: submission-to-display and input-to-display report clock domains and correlation; unsupported
    platforms say unavailable rather than infer display time.

- [ ] 📊 **Improve benchmark usability and load coverage [M]** — Review configuration ergonomics,
  discoverable metrics and presets; exercise scrolling, resize, costly updates, cold/warm pipelines,
  CPU/GPU saturation, multiple windows and refresh rates.
  - Why: decisions need repeatable tail-latency workloads, not just average FPS.
  - Where: `crates/bench/riode-bench/src/{cli,config,runner,recorder,report,stats}.rs`,
    `bench/` manifests. CLI already has scenario/tag/run commands, percentile configuration and
    scenario validation; prioritize missing workloads and discoverability over replacing the system.
  - Likely files: `crates/bench/riode-bench/src/{cli.rs,config.rs,runner.rs,recorder.rs,report.rs,stats.rs}`; `bench/{glass,startup,scroll_demo}/Cargo.toml`.
  - Gate: reproducible configurations report p50/p95/p99, missed deadlines, backlog, environment,
    sample counts and overhead; compare equivalent AppKit workloads where feasible.
  - Needs: share scenario/report infrastructure with `canvas.md`'s large-scene matrix; avoid a second
    benchmark harness.

- [ ] 🔬 **Evaluate build-time pipeline preparation [M]** — Inventory fixed and dynamically composed WGSL,
  signatures, target formats, devices and cache keys; compare build-time validation and pre-generated
  variants, startup prewarming, persistent caches and background compilation.
  - Why: `material_pipeline/lookup.rs` can compile inline when deferral is disabled or dispatch fails;
    `prewarm.rs` joins its worker on drop. Pre-generating shader source is not generally equivalent to
    creating a driver- and device-specific `wgpu::RenderPipeline` at build time.
  - Where: `material_pipeline/{lookup,prewarm,create,compiled,lru}.rs`, `compose/` and `pipeline/`.
    Background compilation and deferral already exist; include `prewarm.rs`'s join-on-drop behavior
    and inline fallback on dispatch failure in the cold-path inventory.
  - Likely files: `crates/engines/riode-engine-wgpu/src/material_pipeline/{lookup.rs,prewarm.rs,compiled.rs,lru.rs,create/material.rs,create/effect.rs}`; composition definitions under `compose/`.
  - Gate: measured cold/warm variant census and feasibility decision cover dynamic paints, binary size,
    cache invalidation, device loss and target platforms; identify removable fallbacks and safe worker
    failure/compilation-error behavior.

- [ ] 🔬 **Audit frame pacing [M]** — Compare `wake = target - estimated cost - margin`, which riode
  already approximates with an average and 1 ms margin, against display feedback, timer jitter,
  missed deadlines, variable refresh and multiple windows. Determine whether the wake anchor should
  be last attempt or last successful present: `WindowSlot::redraw` currently updates `last_present`
  unconditionally, while `RendererCounters.present_interval` is measured only between successful
  backend calls. Examine the Wayland host's choice not to request frame callbacks.
  - Why: an average and a CPU-side last-present timestamp can mispredict the display deadline.
  - Where: `app/runner/pacing.rs` (`compute_target_interval`, `compute_jit_wake`),
    `app/runner/slot.rs`, Wayland `handlers.rs` and surface refresh-rate adapters. The JIT policy
    already uses average compute plus 1 ms, capped at 85% of interval.
  - Likely files: `crates/core/riode-core/src/app/runner/{pacing.rs,slot.rs,frame_flow.rs}`; `crates/platforms/riode-platform-wayland/src/{handlers.rs,redraw.rs}`; pacing tests beside `pacing.rs`.
  - Gate: traces compare wake, work, submission and display where available at 60/120 Hz, deferred
    pipeline frames and surface errors; report tail latency/deadline misses and recommend a policy and
    fallback for missing presentation feedback.

- [ ] 🔬 **Map input-to-render ownership [L]** — Trace input dispatch, reactive updates, layout, scene
  creation, encoding, acquisition, submission and platform thread restrictions; inventory `Rc`,
  mutable resources and extension callbacks that cannot cross threads as-is.
  - Why: separating GPU work alone does not eliminate application or layout stalls.
  - Where: `app/runner/`, `runtime/engine/{input,frame,presentation}.rs`,
    `runtime/scheduler.rs`, `scene/`, wgpu `backend.rs` and `renderer/`. `FrameScheduler` owns
    `Rc<RefCell<ReactiveRuntime>>`; this is a concrete constraint on moving application work.
  - Likely files: `crates/core/riode-core/src/{app/runner/{slot.rs,frame_flow.rs,backend.rs},runtime/engine/{frame.rs,input.rs,presentation.rs},runtime/scheduler.rs,scene/{scene.rs,chunk.rs}}`; `crates/engines/riode-engine-wgpu/src/{backend.rs,renderer/scene.rs}`.
  - Gate: an ownership/thread-affinity diagram identifies feasible boundaries, costs and platform
    constraints; qualify any AppKit comparison by configuration and measurements.
  - Needs: `render-architecture.md`'s renderer publication contract; keep the reactive runtime
    single-owner unless measurements demonstrate a separate need.

- [ ] 📊 **Audit work proportionality [M]** — Measure which stages and how many nodes run for opacity,
  color, translation, text, dimensions and handler changes, including fixed-size containment.
  - Why: `tree/flags.rs` already defines dirty categories and `runtime/boundary.rs` finds layout
    boundaries; the remaining question is propagation and actual work, not adding another flags type.
  - Where: `tree/{flags,invalidation,router,cache}.rs`, `runtime/{scheduler,boundary,diagnostics}.rs`,
    layout and compile pipeline. `DirtyFlags` has MEASURE/LAYOUT/PAINT/INTERACTION/SCROLL plus
    SUBTREE_DIRTY; `mark_node_dirty` propagates measurement to ancestors until a boundary or
    non-content-fitting parent. COMPOSITE and STYLE are not currently flags.
  - Likely files: `crates/core/riode-core/src/{tree/{flags,invalidation,router,cache}.rs,runtime/{scheduler,boundary,diagnostics}.rs,layout/{engine,measure,report}.rs,pipeline/{damage.rs,compile/hierarchy.rs}}`; bench workload manifests.
  - Gate: reproducible small-change/large-tree workloads compare visited nodes, layout, shaping, paint,
    damage and hit testing; flag avoidable work without weakening correctness.

- [ ] 📊 **Audit diagnostics and an inspector [M]** — Inventory existing `FrameDiagnostics`,
  `RendererCounters`, cache counters and GPU timings; expose missing correlation and overload metrics
  through the appropriate bench/devtools surfaces after investigating audience and overhead.
  - Why: existing telemetry includes invalidation, layout, cache hits, combined encode/submit and
    delayed GPU timestamps; a new profiler must complement rather than duplicate it.
  - Where: `runtime/{diagnostics,frame_trace,report,frame_profile}.rs`, wgpu
    `renderer/{scene,gpu_time,encode_census}.rs`, bench recorder/report, runtime devtools.
    Existing payload includes CPU phases, cache/upload/draw counters, delayed GPU phases and
    present interval; physical display latency is explicitly not measured.
  - Likely files: `crates/core/riode-core/src/runtime/{diagnostics.rs,frame_trace.rs,report.rs,frame_profile.rs,engine/devtools.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/{scene.rs,gpu_time.rs,encode_census.rs}`; `crates/bench/riode-bench/src/{recorder.rs,report.rs}`.
  - Gate: a metric inventory specifies availability and overhead; correlate input, snapshot, frame and
    presentation IDs where supported, with skipped snapshots, queue depth, retained hit rate, dirty area
    and pipeline-cache/fallback counts where measurable. Do not add overlapping CPU/GPU times together.

## p2

- [ ] 🔬 **Design latest-state rendering and bounded queues [L]** — Evaluate immutable snapshots and a
  one-slot latest-wins mailbox against ownership and allocation costs; bound GPU frames in flight
  separately. A mailbox alone does not bound compositor queues or display latency.
  - Why: a slow renderer must not accumulate obsolete visual states.
  - Where: `app/runner/`, `runtime/engine/presentation.rs`, `scene/{scene,chunk}.rs`,
    wgpu `backend.rs` and `renderer/scene/encode.rs`; `Rc` runtime ownership currently limits direct
    transfer of complete engine snapshots.
  - Likely files: `crates/core/riode-core/src/{app/runner/{frame_flow.rs,slot.rs,backend.rs},runtime/engine/{presentation.rs,frame.rs},scene/{scene.rs,chunk.rs}}`; `crates/engines/riode-engine-wgpu/src/{backend.rs,renderer/scene/encode.rs}`; publication tests adjacent to the selected seam.
  - Gate: overload simulation and prototype show bounded pending work, reliable wake/shutdown, no lost
    final update, and measured latency versus current behavior.
  - Needs: ownership audit and baseline.

- [ ] 🔬 **Measure explicit GPU backpressure [M]** — Examine actual frames in flight, outstanding submits,
  upload bytes and pending raster jobs under sustained overload. `context.rs` requests
  `desired_maximum_frame_latency: 2`, but that setting alone is not proof every queue is bounded.
  - Why: a bounded snapshot mailbox can still feed a long GPU or compositor queue.
  - Where: wgpu `context.rs`, `renderer/scene/encode.rs`, `renderer/upload.rs`,
    `renderer/presenting.rs` and layer pools. The surface requests latency 2; separately measure
    submissions, uploads, acquired textures and resource-pool retention.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{context.rs,renderer/scene/encode.rs,renderer/upload.rs,renderer/presenting.rs,renderer/layers/ensure.rs,renderer/layers/retained.rs}`; `crates/core/riode-core/src/runtime/diagnostics.rs`.
  - Gate: report actual supported limits and latency/utilization tradeoffs across backends; propose
    separate bounds and latest-pending behavior without blocking input or starving GPU work.

- [ ] 🔬 **Specify semantic input coalescing [M]** — Audit which pointer moves, scroll deltas, resizes and
  reactive updates may be combined; preserve ordered keys, buttons, gesture boundaries and intermediate
  state needed by handlers. Processing transitions and reducing redraws are separate decisions.
  - Why: skipping a picture is safe only when required application semantics survive.
  - Where: `runtime/engine/{input,selection}.rs`, `runtime/pointer_input.rs`,
    `tree/router.rs` and platform `input.rs`/event handlers. Separate event delivery semantics from
    frame invalidation coalescing.
  - Likely files: `crates/core/riode-core/src/{runtime/engine/{input.rs,selection.rs},runtime/pointer_input.rs,input/{event.rs,router.rs,hit.rs}}`; platform input adapters and replay tests.
  - Gate: replay tests prove ordering, accumulated scroll and gesture boundaries, and document semantics
    of deliberately coalesced events.

- [ ] ⚡ **Prototype decoupled execution [XL]** — If the audit and baseline support it, separate input and
  application processing from the expensive rendering boundary, publish complete snapshots and
  schedule latest-state frames without an unbounded queue.
  - Why: rendering backlog and blocking presentation should not unnecessarily delay fresh input.
  - Where: runner/host lifecycle, `FrameScheduler`, tree/reactive runtime, scene publication and
    backend ownership. This crosses core and platform threading models; choose a prototype seam only
    after the ownership map.
  - Likely files: `crates/core/riode-core/src/{app/runner/{winit_host.rs,mod.rs,slot.rs,frame_flow.rs,backend.rs},runtime/{scheduler.rs,engine/frame.rs,engine/presentation.rs},reactive/task.rs,scene/{scene.rs,chunk.rs}}`; `crates/engines/riode-engine-wgpu/src/backend.rs` and platform host adapters.
  - Gate: deterministic slow-render tests retain required events, bound work, present the latest final
    state and preserve damage; compare latency, CPU, memory and throughput against baseline.
  - Needs: ownership, mailbox, `render-architecture.md` generation/damage contracts and input semantics.

- [ ] 🔬 **Evaluate snapshot structural sharing and hot-path storage [L]** — Compare existing generational
  `TreeArena`, scene chunks and renderer batches with immutable shared subtrees, arena-backed
  generations, flattened lists and selective structure-of-arrays storage.
  - Why: full-tree snapshot copies may be costly, but per-node `Arc` can add allocation, atomic and
    locality costs; there is no requirement to turn the framework into an ECS.
  - Where: `tree/{arena,node}.rs`, `scene/{scene,chunk,command}.rs`, compile partition and wgpu
    `renderer/scene_build/`. Existing storage already uses a generational arena and pooled flat
    `Vec<SceneChunk>`; commands and selected resources are shared with `Arc`.
  - Likely files: `crates/core/riode-core/src/{tree/{arena.rs,node.rs},scene/{scene.rs,chunk.rs,command.rs},pipeline/compile/partition.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/{scene_build.rs,scene_build/cache_chunk.rs}`.
  - Gate: benchmark allocations, copying, cache behavior, traversal and memory on sparse and broad
    updates; establish generation lifetime and resource safety before choosing a representation.
  - Needs: ownership audit and work-proportionality baseline.

- [ ] 🔬 **Investigate priority and deadline-aware scheduling [L]** — Inventory current frame budgets
  and deferred work; evaluate critical input/focus/gestures, visible work, normal updates, offscreen
  preparation and idle maintenance with aging, deadlines and cooperative budgets.
  - Why: optional work should not delay interaction, but required work must not be partially presented
    or starved. The scheduler already bounds repeated reactive drain passes.
  - Where: `runtime/scheduler.rs`, `runtime/callback_budget.rs`, `app/runner/pacing.rs`,
    material `prewarm.rs` and resource loaders. Existing scheduler bounds reactive drain passes and
    damps unstable subscribers; task-priority queues and per-stage deadlines are not implied by that.
  - Likely files: `crates/core/riode-core/src/{runtime/{scheduler.rs,callback_budget.rs},app/runner/{pacing.rs,slot.rs},reactive/task.rs}`; `crates/engines/riode-engine-wgpu/src/material_pipeline/prewarm.rs` and resource-loader modules selected by the inventory.
  - Gate: overload scenarios demonstrate bounded input latency, eventual low-priority progress and
    atomic required-frame completion; report deadline misses and cost-estimation errors.

- [ ] 🔬 **Audit first-class virtualization coverage [M]** — Build on `ScrollWindow`'s existing row,
  column and cell windows, overscan and reach notifications rather than introduce a duplicate primitive.
  Investigate lists, trees, tables, grids, editors and canvases, including variable-sized content.
  - Why: large logical datasets need bounded mounted work without breaking focus or accessibility.
  - Where: `primitives/src/scroll/window/{mod,range,reach,tracks}/`, scroll area and
    `examples/scroll_demo/`. Existing API windows rows, columns or cells with overscan/reach; audit
    variable-size tracks and focus/accessibility before broadening public surface.
  - Likely files: `crates/primitives/src/scroll/window/{mod.rs,range.rs,reach.rs,tracks.rs,segment.rs}`; `crates/core/riode-core/src/{input/{focus_request.rs,hit.rs},a11y/tree.rs}`; `examples/scroll_demo/windowed.rs`.
  - Gate: measure mounted/layout/paint work as logical counts grow; identify gaps in variable sizes,
    accessibility, keyboard focus, anchoring and scroll-position stability, with tests for each.

## p3

- [ ] 🔬 **Evaluate cancellation of obsolete CPU work [M]** — Identify safe checkpoints, estimate
  remaining versus restart cost, and design anti-starvation before cancellation.
  - Why: aborting on every new generation can prevent presentation; submitted GPU work generally
    cannot be cheaply cancelled.
  - Where: compile/scene-build loops and `renderer/scene/encode.rs`. Cancellation is only practical
    before GPU submission; don't conflate it with cancelling queued GPU work.
  - Likely files: `crates/core/riode-core/src/{pipeline/compile/{hierarchy.rs,mod.rs},scene/scene.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/{scene_build.rs,scene/encode.rs}`.
  - Gate: sustained input still presents frames, preserves resources and damage, and improves latency
    after accounting for wasted work.

- [ ] 🔬 **Evaluate late-latched composition [L]** — Identify scroll translations, cursor positions, drag
  previews, opacity or transforms that can update late without invalidating layout or prepared content.
  - Why: safe late updates may reduce apparent latency without rebuilding content.
  - Where: `scene/chunk.rs`, wgpu `renderer/scroll.rs`, retained layers and final composite passes;
    verify hit-test/layout transforms stay consistent with any visual-only late transform.
  - Likely files: `crates/core/riode-core/src/{scene/chunk.rs,tree/pose.rs,input/hit.rs}`; `crates/engines/riode-engine-wgpu/src/{renderer/scroll.rs,renderer/layers/retained.rs,renderer/scene_pass/layer_ops/end.rs}`.
  - Gate: consistency contract and measurements cover clips, hit testing, effects, damage, accessibility,
    exposed edges and stale content; reject arbitrary layout-affecting updates.

- [ ] 🔬 **Evaluate independent composition [XL]** — Study cached content and composition running at
  different rates, including memory, synchronization, invalidation and exposed-region costs.
  - Why: composition may stay responsive during slow content regeneration only while retained content
    covers the visible area.
  - Where: `scene/`, wgpu `renderer/layers/`, retained targets, scroll and host presentation. Existing
    retained layers/chunks are not evidence of an independently scheduled compositor.
  - Likely files: `crates/core/riode-core/src/{scene/{scene.rs,chunk.rs},app/runner/{backend.rs,frame_flow.rs}}`; `crates/engines/riode-engine-wgpu/src/{renderer/layers/{retained.rs,cache.rs},renderer/scroll.rs,renderer/presenting.rs}`.
  - Gate: measured feasibility report states achievable rates and failure modes under load and compares
    the approach against simpler decoupling.

- [ ] 🔬 **Evaluate retained raster tiles [L]** — Compare independently managed content tiles with the
  existing retained chunks, damage and screen-tile chunk-selection index; an index is not itself a
  raster tile cache.
  - Why: large scrolling surfaces may benefit from partial raster reuse, prefetch and eviction, at the
    cost of texture memory, seams, synchronization and effect dependencies.
  - Where: wgpu `renderer/scene_build/{damage,selection,cache_chunk}.rs`, `renderer/scroll.rs`,
    `renderer/layers/`. Existing screen-tile index selects scene chunks for damage; it is not a
    per-tile texture cache.
  - Likely files: `crates/core/riode-core/src/scene/{tiles.rs,chunk_index.rs,scene_image.rs}`; `crates/engines/riode-engine-wgpu/src/renderer/{scene_build/{damage.rs,selection.rs,cache_chunk.rs},scroll.rs,layers/{cache.rs,ensure.rs}}`.
  - Gate: compare memory, raster time and latency on large documents; verify seams, effects, damage,
    eviction and optional parallel rasterization against full redraw.

- [ ] 🔬 **Evaluate predictive resource preparation [M]** — Examine velocity-based lookahead
  `position + velocity × horizon` for windowing, glyphs, images, shaping and pipeline prewarming;
  existing `ScrollWindow` reach and overscan provide a starting point.
  - Why: speculative preparation can hide latency but must not mutate application state or take
    resources needed by active interaction.
  - Where: `primitives/src/scroll/window/{reach,range}.rs`, image loaders, glyph atlas/cache and
    material `prewarm.rs`; current reach notifications are edge-crossing signals, not velocity
    prediction.
  - Likely files: `crates/primitives/src/scroll/window/{reach.rs,range.rs,mod.rs}`; image resource/cache modules; `crates/engines/riode-engine-wgpu/src/{material_pipeline/prewarm.rs,command/text/residency.rs,renderer/glyph_stats.rs}`.
  - Gate: compare hit rate, wasted work, memory and input latency for direction changes and incorrect
    predictions; enforce cancellation and CPU/GPU budgets.

- [ ] 🔬 **Evaluate opt-in adaptive quality [L]** — Study deferring prefetch or reducing selected blur,
  shadow or offscreen-layer costs under sustained overload, with explicit policy and recovery.
  - Why: optional degradation may preserve responsiveness, but visual correctness, text, active controls,
    accessibility and application requirements must take precedence.
  - Where: material/effect composition, layer/backdrop passes, scheduling and engine options.
    Keep policy opt-in and avoid changing application-authored content or text/control quality.
  - Likely files: `crates/engines/riode-engine-wgpu/src/{options.rs,compose/,renderer/scene_pass/layer_ops/,renderer/layers/}`; `crates/core/riode-core/src/{app/runner/pacing.rs,runtime/scheduler.rs}`.
  - Gate: measured overload/recovery behavior, hysteresis and opt-in controls; identify effects that
    cannot safely degrade and ensure required work and final state are not silently dropped.
