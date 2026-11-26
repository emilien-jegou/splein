# Measurement coverage (phase 1)

Phase 1 exists to replace modelled numbers with observed ones. This file records
what the benchmark can actually observe today, what it cannot, and why the
remaining gaps are acceptable at this stage.

All counters below are additive: an app or backend that does not emit them keeps
working, and no existing metric changes meaning.

## 1. Which metrics exist for each per-process cost row

[problem.md](problem.md) lists the costs a standalone riode process pays. The
table below maps each row to the measurement that covers it.

| Cost (from `problem.md`) | Metric | Coverage and caveat |
|---|---|---|
| wgpu `Device`/`Queue` + driver heaps | `system.process_gpu_bytes`, `system.process_pss_bytes` | Engine-summed texture and buffer bytes, plus PSS for everything the driver allocates on top. Driver heaps themselves have no byte API. |
| Swapchain + window-sized intermediate textures, scroll scratch | `system.process_gpu_bytes` | Booked by the owner of each texture (`WgpuContext` for the persistent target, the renderer for scroll scratch). GPU work stays per surface; surfaces are not separately attributed yet. |
| Dynamically compiled material/effect pipelines | `system.startup_renderer_pipelines_ns`, `system.startup_renderer_pipelines_gpu_bytes` | The duration is measured per phase. Pipeline **object count** is tracked by wgpu, but pipeline **bytes** are not exposed by the resolved `wgpu-core`, so the byte metric is only the engine-owned allocation delta of that phase (currently zero) — compile memory still shows up in PSS. |
| Glyph atlas + raster cache | `system.process_gpu_bytes` (GPU), PSS/USS (CPU caches) | The atlas texture books its full 2048×2048 R8 size (4 MiB). CPU-side glyph bitmaps are inside PSS/USS by construction. |
| Image cache | `system.process_gpu_bytes` | Each uploaded image books its actual mip chain; CPU-side decoded bytes are process memory. Caps remain `MAX_IMAGE_BYTES = 32 MiB` and `MAX_CACHED_IMAGES = 64`. |
| Embedded default font `inter-var.ttf` | `system.process_pss_bytes` vs `system.process_rss_bytes` | File-backed clean pages: RSS counts them per mapper, PSS divides them. There is no separate font counter; the gap between RSS and PSS is the observable. |
| Scene graph, layout, shaping caches, app logic | `system.process_pss_bytes`, `system.process_uss_bytes` | No dedicated counter, deliberately: these are application state and should not be shared. USS is what embedding/hosting can actually eliminate. |

The practical reading:

- **CPU-side cost is fully covered** by the three process-memory series (RSS,
  PSS, USS). PSS is the headline number for topology comparisons; USS is the
  ceiling on what a shared renderer can save.
- **GPU-side cost is covered for resources riode creates** (textures and
  buffers), not for driver-internal heaps or swapchain allocation. That residual
  is still visible in PSS.

## 2. Is GPU initialization memory tracked?

Yes, for engine-owned allocations, at two granularities:

1. **Per startup phase.** `BackendStartupPhaseTiming` carries
   `allocated_bytes`, and the WGPU backend fills it from the process GPU total
   around renderer construction. The benchmark exposes:
   - `system.startup_renderer_pipelines_gpu_bytes`
   - `system.startup_renderer_resources_gpu_bytes`

   These describe bytes the phase **left allocated**, not bytes it transiently
   allocated and freed.
2. **Steady state.** `system.process_gpu_bytes` is sampled alongside process
   memory during the scenario. It is a process-wide total (never reset by
   sampling), so it keeps rising as caches fill and drops when resources are
   released.

What is **not** tracked, and why:

- **Driver heaps / allocator overhead.** `wgpu-core 0.21.1` exposes object
  counts (`Instance::generate_report`) but no byte totals and no
  `generate_allocator_report`. Bytes are therefore summed by the engine from the
  resources it creates. The sum is exact for riode's resources, missing only
  driver padding, alignment, and internal heaps.
- **Pipeline byte size.** Object counts only, for the same reason.
- **Swapchain/OS allocation.** Owned by the platform, not the engine; PSS still
  sees it.

The accounting is verified by tests: `crates/engines/riode-engine-wgpu/tests/gpu_memory.rs`
asserts that a renderer's booked bytes equal the process-total delta for every
resource it creates, that the wgpu registry sees at least as many textures, and
that dropping the renderer releases exactly what it booked.

## 3. Does one shared process speed app launch?

**Not answered yet — by design.** The phases needed to answer it are already
measured per app:

- `system.startup_logging_ns`
- `system.startup_window_ns`
- `system.startup_ui_build_ns`
- `system.startup_backend_ns`
- `system.startup_hot_reload_ns`
- `system.startup_wgpu_instance_surface_ns`
- `system.startup_adapter_selection_ns`
- `system.startup_device_request_ns`
- `system.startup_surface_setup_ns`
- `system.startup_renderer_pipelines_ns`
- `system.startup_renderer_resources_ns`
- `system.process_start_to_first_render_ns`

What can already be said from the phase split: a shared host removes the
per-app wgpu instance, adapter selection, device request, and renderer
pipeline/resource construction **from the app process**; those phases happen
once per host boot. What a shared host does **not** obviously remove is window
creation, UI build, and — critically — the first transaction over the transport,
which has not been implemented or benchmarked yet.

So the honest statement is: the launch-time saving is measurable per phase today
and is expected to be the four wgpu/renderer phases plus any pipeline-cache
misses, but it must not be claimed as a win until the hosted transport exists and
gate G2 measures handshake plus first-transaction latency. A warm host may make a
new component appear almost instantly; a cold host may make it slower than a
standalone launch. Both outcomes are plausible and both are testable with the
existing counters. The first observed split (section 4) puts ~218 ms of a
~235 ms launch in WGPU/device/surface setup, so the upper bound for a launch-time
win is large — and so is the cost of getting the transport wrong.

## 4. First observed numbers

Recorded 2026-11-25 on the development machine (Hyprland/Wayland session, RTX
2070 Max-Q, release build, dirty tree). Five repetitions per scenario; scenario
values are medians.

| Scenario | Peak PSS | End USS | Peak RSS | Live GPU bytes |
|---|---|---|---|---|
| `memory_empty` (120 warmup + 600 frames) | 123.4 MiB | 107.3 MiB | 155.4 MiB | 8.0 MiB |
| `memory_lorem_mixed` (same window) | 123.6 MiB | 107.5 MiB | 155.6 MiB | 8.0 MiB |

A direct steady-state sample of the app process (`smaps_rollup`) gives the split
the summary does not: PSS 128.1 MiB, USS 111.7 MiB, of which 86.5 MiB is private
clean, 25.2 MiB private dirty, and 48.8 MiB shared clean.

The renderer in isolation (`crates/engines/riode-engine-wgpu/examples/memory_probe.rs`,
headless, no UI):

| Process | PSS | USS | private clean | private dirty |
|---|---|---|---|---|
| Empty app | 128.1 MiB | 111.7 MiB | 86.5 MiB | 25.2 MiB |
| Renderer only | 95.7 MiB | 79.7 MiB | 55.8 MiB | 23.9 MiB |

Concurrent runs expose the marginal costs that `(N-1) × R` needs:

| Pair | First | Second | Sum |
|---|---|---|---|
| Two empty apps | 127.5 MiB | 93.1 MiB | 220.6 MiB |
| Two renderer stacks | 70.3 MiB | 104.7 MiB | 175.0 MiB |

Startup decomposition for `white` (one frame):

| Phase | Median |
|---|---|
| Process start → first render | 235.4 ms |
| WGPU instance + surface | 73.0 ms |
| Adapter selection | 8.4 ms |
| Device request | 94.6 ms |
| Surface setup | 42.0 ms |
| Renderer pipelines | 2.3 ms, 0.0 MiB |
| Renderer resources | 3.5 ms, 6.2 MiB |

Reading these:

- The ~155 MiB RSS baseline reproduces the "~152 MB" figure in
  [problem.md](problem.md); PSS says ~128 MiB is the physical footprint, and USS
  ~112 MiB, of which only ~80 MiB is the removable renderer share. See
  [estimates.md](estimates.md) for the revised arithmetic.
- Live GPU bytes are ~8 MiB, of which the 4 MiB glyph atlas and two
  window-sized RGBA textures (persistent target + scroll scratch) dominate. This
  is an order of magnitude smaller than the CPU footprint, so GPU savings alone
  will not decide the architecture.
- Per-app startup is ~235 ms, of which ~218 ms is WGPU/device/surface setup and
  only ~6 ms is renderer construction. A warm host can plausibly remove most of
  the former, but the transport's first transaction is not measured yet.
- The text-heavy scenario is within 0.2 MiB PSS of the empty one, so these
  fixtures do not stress the image/atlas caches; a cache-pressure scenario is
  still needed before generalising `R`.

These are development-machine observations, not controlled-runner results.
Re-run with a pinned Weston/driver setup before treating them as a baseline.

## 5. Reasons behind the measurement design

- **Measure before deciding (D8).** The shareable fraction `R` is unknown, and
  every phase-4+ item costs weeks. A wrong `R` would justify the wrong
  architecture.
- **PSS is the headline, USS is the ceiling.** RSS double-counts shared pages
  and makes sharing look worthless. PSS approximates physical use; USS bounds
  what moving code out of the process can save. Both are needed, so all three
  are sampled together rather than as selectable metrics.
- **Keep counters additive.** Existing dashboards and comparisons must keep
  working, so new metrics are opt-in and derived from data already produced by
  the backend whenever possible.
- **Ownership follows the texture, not the call site.** Booking is attached to
  the object that owns the GPU resource (`GpuAllocation` RAII tokens). This is
  why the persistent target is booked by `WgpuContext` while the renderer only
  reports it: one owner, one booking, no double count.
- **Report counts from wgpu, bytes from the engine.** wgpu can count objects but
  cannot size them; keeping counts and bytes separate makes a leak (a count that
  grows across frames) distinguishable from a cache (bytes that plateau).
- **Do not invent a launch-speed claim.** Phase timings are necessary but not
  sufficient; the transport's first-transaction cost decides the answer, so it
  waits for gate G2.
