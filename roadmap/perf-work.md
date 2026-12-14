# Frame performance and responsiveness

Investigate responsiveness under load before changing the architecture. Priorities are local to this
feature; AppKit parity is not assumed. Preserve meaningful state transitions while allowing obsolete
visual representations to be skipped.

## p1

- [ ] 📊 **Instrument CPU frame operations** — Measure swapchain acquisition wait, pipeline compile
  duration and synchronous fallback count/reason, command encoding and CPU queue submission time.
  - Why: total frame time cannot distinguish computation from driver waiting.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/`, `material_pipeline/`, `crates/bench/riode-bench/`.
  - Gate: controlled probes exercise each operation, with frame/surface attribution and missing samples
    distinguished from zero.

- [ ] 📊 **Measure GPU execution and synchronization** — Extend existing timestamp queries to relevant
  passes and investigate CPU waits and GPU dependency/idle time; report unsupported measurements.
  - Why: CPU submit time does not measure GPU execution or GPU waiting.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/gpu_time.rs`, `crates/bench/riode-bench/`.
  - Gate: known GPU workloads yield asynchronous samples without same-frame blocking readback, with
    capability and instrumentation overhead reported.

- [ ] 📊 **Measure input and presentation latency** — Correlate input, frame generation, submission and
  actual presentation using platform feedback where available.
  - Why: a `present` call is not a displayed frame.
  - Where: `crates/core/riode-core/src/app/runner/`, `crates/platforms/`, `crates/bench/riode-bench/`.
  - Gate: submission-to-display and input-to-display report clock domains and correlation; unsupported
    platforms say unavailable rather than infer display time.

- [ ] 📊 **Improve benchmark usability and load coverage** — Review configuration ergonomics,
  discoverable metrics and presets; exercise scrolling, resize, costly updates, cold/warm pipelines,
  CPU/GPU saturation, multiple windows and refresh rates.
  - Why: decisions need repeatable tail-latency workloads, not just average FPS.
  - Where: `crates/bench/riode-bench/`, `bench/`.
  - Gate: reproducible configurations report p50/p95/p99, missed deadlines, backlog, environment,
    sample counts and overhead; compare equivalent AppKit workloads where feasible.

- [ ] 🔬 **Evaluate build-time pipeline preparation** — Inventory fixed and dynamically composed WGSL,
  signatures, target formats, devices and cache keys; compare build-time validation and pre-generated
  variants, startup prewarming, persistent caches and background compilation.
  - Why: `material_pipeline/lookup.rs` can compile inline when deferral is disabled or dispatch fails;
    `prewarm.rs` joins its worker on drop. Pre-generating shader source is not generally equivalent to
    creating a driver- and device-specific `wgpu::RenderPipeline` at build time.
  - Where: `crates/engines/riode-engine-wgpu/src/compose/`, `material_pipeline/`, `pipeline/`.
  - Gate: measured cold/warm variant census and feasibility decision cover dynamic paints, binary size,
    cache invalidation, device loss and target platforms; identify removable fallbacks and safe worker
    failure/compilation-error behavior.

- [ ] 🔬 **Audit frame pacing** — Compare `wake = target - estimated cost - margin`, which riode
  already approximates with an average and 1 ms margin, against display feedback, timer jitter,
  missed deadlines, variable refresh and multiple windows. Examine the Wayland host's choice not to
  request frame callbacks.
  - Why: an average and a CPU-side last-present timestamp can mispredict the display deadline.
  - Where: `crates/core/riode-core/src/app/runner/pacing.rs`, `slot.rs`, `crates/platforms/riode-platform-wayland/src/handlers.rs`.
  - Gate: traces compare wake, work, submission and display where available at 60/120 Hz and under
    spikes; recommend a policy and a fallback for missing presentation feedback.

- [ ] 🔬 **Map input-to-render ownership** — Trace input dispatch, reactive updates, layout, scene
  creation, encoding, acquisition, submission and platform thread restrictions; inventory `Rc`,
  mutable resources and extension callbacks that cannot cross threads as-is.
  - Why: separating GPU work alone does not eliminate application or layout stalls.
  - Where: `crates/core/riode-core/src/app/runner/`, `runtime/`, `crates/engines/riode-engine-wgpu/`.
  - Gate: an ownership/thread-affinity diagram identifies feasible boundaries, costs and platform
    constraints; qualify any AppKit comparison by configuration and measurements.

## p2

- [ ] 🔬 **Design latest-state rendering and bounded queues** — Evaluate immutable snapshots and a
  one-slot latest-wins mailbox against ownership and allocation costs; bound GPU frames in flight
  separately. A mailbox alone does not bound compositor queues or display latency.
  - Why: a slow renderer must not accumulate obsolete visual states.
  - Where: runner/backend seam, scene representation and wgpu submission.
  - Gate: overload simulation and prototype show bounded pending work, reliable wake/shutdown, no lost
    final update, and measured latency versus current behavior.
  - Needs: ownership audit and baseline.

- [ ] 🔬 **Preserve damage across skipped snapshots** — Accumulate or recompute damage relative to
  the actual retained-content baseline, including ordered scroll shifts, overlays, resize, resources,
  deferred or failed presents; fall back to full repaint when correctness is uncertain.
  - Why: skipped damage or pixel shifts leave stale retained pixels.
  - Where: `crates/core/riode-core/src/runtime/` damage and `crates/engines/riode-engine-wgpu/src/renderer/scroll.rs`.
  - Gate: skipped-generation output equals a full redraw for overlapping damage, multiple shifts,
    failed presents and resize; define when the baseline advances.
  - Needs: latest-state design.

- [ ] 🔬 **Specify semantic input coalescing** — Audit which pointer moves, scroll deltas, resizes and
  reactive updates may be combined; preserve ordered keys, buttons, gesture boundaries and intermediate
  state needed by handlers. Processing transitions and reducing redraws are separate decisions.
  - Why: skipping a picture is safe only when required application semantics survive.
  - Where: runner input, routing and platform event adapters.
  - Gate: replay tests prove ordering, accumulated scroll and gesture boundaries, and document semantics
    of deliberately coalesced events.

- [ ] ⚡ **Prototype decoupled execution** — If the audit and baseline support it, separate input and
  application processing from the expensive rendering boundary, publish complete snapshots and
  schedule latest-state frames without an unbounded queue.
  - Why: rendering backlog and blocking presentation should not unnecessarily delay fresh input.
  - Where: host/runner seam and renderer boundary selected by the audit.
  - Gate: deterministic slow-render tests retain required events, bound work, present the latest final
    state and preserve damage; compare latency, CPU, memory and throughput against baseline.
  - Needs: ownership, mailbox, damage and input semantics decisions.

## p3

- [ ] 🔬 **Evaluate cancellation of obsolete CPU work** — Identify safe checkpoints, estimate
  remaining versus restart cost, and design anti-starvation before cancellation.
  - Why: aborting on every new generation can prevent presentation; submitted GPU work generally
    cannot be cheaply cancelled.
  - Where: scene preparation and CPU command encoding chosen by the prototype.
  - Gate: sustained input still presents frames, preserves resources and damage, and improves latency
    after accounting for wasted work.

- [ ] 🔬 **Evaluate late-latched composition** — Identify scroll translations, cursor positions, drag
  previews, opacity or transforms that can update late without invalidating layout or prepared content.
  - Why: safe late updates may reduce apparent latency without rebuilding content.
  - Where: retained scene, scroll shifts and final composition.
  - Gate: consistency contract and measurements cover clips, hit testing, effects, damage, accessibility,
    exposed edges and stale content; reject arbitrary layout-affecting updates.

- [ ] 🔬 **Evaluate independent composition** — Study cached content and composition running at
  different rates, including memory, synchronization, invalidation and exposed-region costs.
  - Why: composition may stay responsive during slow content regeneration only while retained content
    covers the visible area.
  - Where: render scene, retained targets and host presentation.
  - Gate: measured feasibility report states achievable rates and failure modes under load and compares
    the approach against simpler decoupling.
