# Built-in metrics and markers

The manifest's metric registry is built into `riode-bench`. Select the exact
IDs below in capture profiles, primary metrics, comparisons, and reports.
Durations are stored in nanoseconds (`ns`); percentages are in percent (`%`).

## Frame metrics

Frame metrics are host-side observations collected from the engine's frame
diagnostics and the active presentation backend. They describe different
portions of a frame and are not necessarily additive.

| ID | Meaning | Availability and caveats |
| --- | --- | --- |
| `frame.total_ns` | Elapsed time for the engine frame and backend presentation path. | Host elapsed time, not GPU execution time or display cadence. |
| `frame.reactivity_ns` | Reactive ticker and post-layout work. | Engine phase timing. |
| `frame.layout_ns` | Layout commit and layout resolution. | Engine phase timing. |
| `frame.spatial_ns` | Damage/spatial planning. | Engine phase timing. |
| `frame.compile_ns` | Scene compilation for presentation. | Engine phase timing. |
| `frame.raster_ns` | Backend-reported rasterization duration. | Backend-defined host duration; not GPU execution time. |
| `frame.present_ns` | Backend-reported conversion/presentation duration. | Backend-defined. The current WGPU backend reports zero here; do not interpret that zero as measured display or flip latency. |
| `frame.present_interval_ns` | Time between successive successful backend present-call completions. | Optional. It is not a refresh-period or scanout timestamp. A frame without a successful presentation has no value; the first successful presentation has no previous completion to compare against. Backend support and behavior vary. |
| `frame.scene_build_ns` | Host CPU time lowering/caching scene chunks into renderer batches. | Optional renderer diagnostic; on WGPU it includes glyph rasterization and image-cache-miss uploads that occur during lowering, so it overlaps the corresponding semantic markers. |
| `frame.upload_cpu_ns` | Host CPU time issuing atlas and vertex-buffer upload operations. | Optional renderer diagnostic; excludes GPU transfer completion. On WGPU, image uploads are included in `marker.gpu_upload` but not this narrower frame timer. |
| `frame.encode_submit_cpu_ns` | Host CPU time encoding and submitting GPU commands. | Optional renderer diagnostic; not GPU execution time. |

`frame.present_interval_ns` is especially easy to misread. For a 60 Hz display,
a value near 16.7 ms may coincide with the display period, but this metric only
measures spacing between successful backend calls. It does not prove when a
frame reached the screen or whether a refresh was missed. Some frames can lack
an interval sample even when the metric is requested.

The `frame.*` duration IDs are lower-is-better host-time metrics. Requesting
one in a capture profile makes it a demanded metric; if the selected scenario
cannot produce it, validation fails rather than fabricating a value. Optional
renderer metrics are backend-dependent and can be absent when that backend does
not report the corresponding counter.

## Semantic marker metrics

Semantic markers are opt-in, synchronous host CPU probes. Each demanded marker
produces a duration series under `marker.<name>` and a per-frame call count
under `marker.<name>.calls`. The duration IDs are the built-in selectable
metrics:

| Marker in RON | Duration metric ID | Scope |
| --- | --- | --- |
| `TextCache` | `marker.text_cache` | Text shape-cache lookup and text shaping on a miss; does not include renderer glyph rasterization. |
| `ReactiveUpdate` | `marker.reactive_update` | Pre-layout and post-layout subscriber/binding drains, including reactive child rebuilding and reconciliation. Two scopes can contribute in one frame. |
| `LayoutResolve` | `marker.layout_resolve` | Layout execution (full-tree or boundary layout); excludes subscriber draining and reconciliation. |
| `TickerAdvance` | `marker.ticker_advance` | Advancing frame-driven tickers, including the no-time-advance poll when no animation quantum elapsed. |
| `PostLayout` | `marker.post_layout` | Registered post-layout callbacks, such as geometry-dependent updates. |
| `RasterBatch` | `marker.raster_batch` | Broad WGPU render-scene lowering through command encoding/submission; includes nested glyph and upload work, not just batch construction. |
| `GlyphRaster` | `marker.glyph_raster` | WGPU per-glyph rasterizer calls, including its bitmap-cache lookup and cache-miss rendering. |
| `GpuUpload` | `marker.gpu_upload` | Host work for atlas and vertex-buffer uploads plus image texture creation, mip preparation, and texture writes. Not transfer-completion or GPU execution time. |
| `EventDispatch` | `marker.event_dispatch` | Queued pointer, keyboard, and wheel dispatch as one batch; no probe is emitted on frames without queued input. |

Marker scopes are inclusive and may overlap or nest; do not assume their
durations sum to `frame.total_ns`. A marker invoked with zero measured duration
is a valid zero sample. A demanded marker with no observed probe is unavailable
and causes validation to fail.

## System metrics

System metrics are scenario-level observations and are not per-frame timeseries.

| ID | Unit | Meaning | Availability and caveats |
| --- | --- | --- | --- |
| `system.process_cpu_user_ns` | ns | Process user CPU time over the measured scenario window. | Whole process, including recorder work; unavailable where process CPU accounting is unsupported. |
| `system.process_cpu_system_ns` | ns | Process system CPU time over the measured scenario window. | Same process-wide scope and platform caveat as user CPU time. |
| `system.process_cpu_utilization_pct` | % | `(user CPU time + system CPU time) / wall time × 100`. | Percent of one logical CPU; can exceed 100% for a multithreaded process. |
| `system.process_start_to_first_render_ns` | ns | Time from the client-supplied process-entry instant to the first successful presentation. | Requires `BenchExtension::set_process_started_at`; excludes Cargo build and loader time before `main`. |
| `system.process_gpu_bytes` | B | Live engine-owned GPU bytes at the sample point: textures and buffers the renderer created, booked into that renderer's own ledger (the name is historical — with one renderer per process it is the process total). | Sampled with process memory, not per frame. wgpu exposes object counts but no byte API, so this is a manual sum: exact for riode-owned resources, excluding driver heaps, alignment, and swapchain allocation. Unsupported backends report nothing. |
| `system.startup_renderer_pipelines_gpu_bytes` | B | GPU bytes the renderer pipeline-construction phase left allocated. | Only emitted when the backend accounts for the phase; currently the WGPU backend. Does not include pipeline object sizes, which wgpu does not expose. |
| `system.startup_renderer_resources_gpu_bytes` | B | GPU bytes the renderer resource-construction phase left allocated (atlas, staging buffers, scroll scratch). | Same accounting and caveats as the pipeline-phase bytes; the context's persistent target is booked before this phase. |
| `system.gpu_utilization_pct` | % | Mean device utilization from the NVIDIA telemetry collector. | Sampled asynchronously with `nvidia-smi`; device-wide, not attributable to this process. Unavailable without a supported collector/device. |

Unsupported system collectors are marked unavailable with a reason; the
recorder does not substitute zero.

## Built-in summary values that are not metric IDs

Some useful output is derived or summarized without a `MetricId`:

- **Startup frames:** the recorder retains the initial frame-total samples used
  by the CLI's startup budget scorecard. The scorecard compares mean host frame
  time over the initial display-rate window with the effective refresh budget.
- **Lifecycle milestones:** `window_appeared`, `first_render`, and
  `visual_settled` are one-shot events with elapsed time and origin, not
  `system.*` metrics. The extension observes native window visibility and a
  successful first presentation; only the client can define a real
  visual-settled condition.
- **Process memory:** the summary reports baseline, mean, peak, and end samples for
  three series. These are not members of the selectable built-in metric registry;
  all three are sampled together, periodically during the scenario. Use a
  sustained workload (not a one-frame startup scenario) when comparing memory.
  - `resident_bytes` — RSS, `/proc/self/status` `VmRSS` (or `smaps_rollup` `Rss`).
    Sums shared pages once per process, so it *cannot* show a saving from sharing.
  - `proportional_*_bytes` — PSS, `/proc/self/smaps_rollup` `Pss`. Shared pages are
    divided among mappers, so summing PSS across processes approximates physical
    use. **Use this to compare alternative process topologies.**
  - `unique_*_bytes` — USS, `Private_Clean + Private_Dirty`. Private pages only:
    exactly the memory that moving code into a shared process can eliminate.

  On a kernel without `smaps_rollup`, PSS and USS fall back to RSS (conservative:
  it overstates private cost and never fabricates a saving). The `source` field
  records which path was taken.
- **GPU memory:** `system.process_gpu_bytes` (live) and the startup-phase byte
  metrics are bookkeeping, not driver reports. They cover riode-owned textures
  and buffers at the moment they are created and released; they deliberately do
  not guess driver-side overhead. Use them with PSS: together, engine-owned
  bytes and the process's proportional footprint describe GPU cost without
  double-counting.

Marker availability is backend/workload dependent. Renderer markers are only
probed by the WGPU backend. A marker with no probe during the sample window is
reported unavailable; frames with no calls within an otherwise-supported
marker scope contribute zero duration.

See [Client API](client-api.md) for milestone and process-start instrumentation.
