Here is the complete, consolidated `benchmark.md` document incorporating all discussed requirements, the finalized CLI design, RON configuration, marker contracts, and visual terminal interfaces.

---

# `benchmark.md`

# Riode Benchmark Suite Specification

## 1. Architectural Principles

1. **Semantic Contract over Trace Dumps**:
   The benchmarking system eliminates arbitrary stack and function traces. Instead, performance observation relies on fixed, high-level **Semantic Markers** (`Marker::TextCache`, `Marker::LayoutResolve`, etc.) and explicit frame/system metrics. Implementation details never leak into benchmark records.
2. **Explicit Demand & Zero Persistent Waste**:
   Scenarios explicitly declare what markers and metrics they demand. What is not demanded is neither measured nor persisted. Raw span trees and unbounded event logs are never written to the database; only computed percentiles (p50, p95, p99, min, max, stddev) and declared timeseries are stored.
3. **Ergonomic CLI Operations**:
   Comparison across revisions (Git or Jujutsu) uses one-line commands with directional flags (`-l` and `-r`), time/rev shortcuts (`@last`, `@7d`), automated deviation coloring, and strict environment validation.
4. **Unified Configuration**:
   All benchmark configurations, scenario declarations, thresholds, and runner parameters reside exclusively in `benchmark.ron`.

Persist the declared distribution summaries and only explicitly declared,
bounded timeseries. A timeseries declaration specifies metric, sampling
resolution, and maximum points; it is not an implicit license to retain every
raw frame or event. Unrequested metrics, arbitrary trace spans, and unbounded
event logs are neither collected nor persisted. A recording reports dropped
samples and is invalid for regression claims when its declared sample set is
incomplete.

The current implementation's summary JSON schema 2 gives each frame metric a
qualified `frame.*` ID and stores demanded marker distributions separately under
their qualified `marker.*` IDs with unit (`ns`), direction (`lower`), and
capability (`host_cpu`). It also retains marker availability/reasons, action
distributions, lifecycle milestone times/origins, process-memory summary, and
sample/drop counts. Quantiles use nearest-rank selection: sort ascending and
choose the 1-based `ceil(p*n)` observation, with no interpolation. A required
marker contributes one sample per measured frame; an invoked scope with zero
duration is a measured zero, while an unavailable marker is a validation error.
Schema-3 recordings persist demanded distributions plus declared timeseries
only. A declaration names a qualified metric, frame resolution, and maximum
point count. Raw frame/event chunks remain readable for legacy schema-1/2 runs
but are not written by schema-3 recordings. Arbitrary trace-span and component
event samples are therefore unavailable in new runs. Scenario-declared action
durations and action-to-present observations are bounded by the run's
`sample_frames` limit.

---

## 2. In-Engine Semantic Marker Contract

Global semantic markers represent engine-wide phases. They are decoupled from specific components, widgets, or function names.

### 2.1 Marker Definition
```rust
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    TextCache,       // Glyph rasterization, layout cache queries & shaping
    LayoutResolve,   // Flexbox, grid, intrinsic measurement & constraint solving
    RasterBatch,     // Chunk compilation, damage rect evaluation & draw call prep
    GpuUpload,       // Host-to-device buffer transfers (vertices, textures, atlases)
    EventDispatch,   // Hit-testing, gesture dispatch & event propagation
}
```

### 2.2 Instrumentation Usage
When benchmarking is inactive, markers compile down to zero-overhead probes. When active, markers roll into lightweight per-scenario accumulators without heap allocations:

```rust
// Scoped duration marker
{
    let _probe = bench::probe(Marker::TextCache);
    // ... internal font shaping / glyph cache lookup ...
}

// Global lifecycle milestones (used for startup tracking)
bench.milestone(Milestone::WindowAppeared, MilestoneOrigin::Backend)?;
bench.milestone(Milestone::FirstRender, MilestoneOrigin::Engine)?;
bench.milestone(Milestone::VisualSettled, MilestoneOrigin::Client)?;

// Explicit scenario mutation actions
let action = bench.action("row_swap");
table.swap_rows(10, 20);
action.finish();
```

`Marker` and `Milestone` are closed, typed enums. Their stable config and
storage identifiers are snake case (`TextCache` is `text_cache`); arbitrary
strings are reserved for application-defined action and metadata names.
`probe` returns a scope guard, and the same API must be a no-op when collection
is disabled. Scenario demand selects which marker values are accumulated;
markers not demanded by the active scenario are not recorded. A probe measures
host CPU elapsed time, not asynchronous GPU execution. The action guard marks
an application-owned synchronous interval; explicit start/end handles are used
when the work spans callbacks or async boundaries. The explicit API returns an
opaque `ActionToken`, consumed by `action_end(token)`; same-name actions may
overlap and finish out of order.

Milestones use one monotonic clock origin per run. A milestone may be emitted
once per run; duplicate emissions are invalid and must be reported by
validation, not silently overwrite the first timestamp. Their canonical order
is `window_appeared`, `first_render`, `visual_settled`; origin is one of
`client`, `engine`, or `backend`. Emit only when the event is observable.

---

## 3. Configuration Specification (`benchmark.ron`)

```ron
(
    schema_version: 2,
    // Global sensitivity brackets
    thresholds: (
        // Any regression exceeding critical_pct is colored bold red (▲▲)
        noticeable_pct: 2.0,  // Warning begins at an absolute cost delta of 2%
        critical_pct: 5.0,    // Failure begins above a cost delta of 5%
    ),

    // Registered global semantic markers
    markers: [
        "text_cache",
        "layout_resolve",
        "raster_batch",
        "gpu_upload",
        "event_dispatch",
    ],
    metrics: [
        (id: "frame.total_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.reactivity_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.layout_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.spatial_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.compile_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.raster_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.present_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "frame.present_interval_ns", unit: "ns", aggregation: "distribution", direction: "lower", source: "frame", capability: "host_cpu"),
        (id: "marker.layout_resolve", unit: "ns", aggregation: "distribution", direction: "lower", source: "marker", capability: "host_cpu"),
        (id: "marker.text_cache", unit: "ns", aggregation: "distribution", direction: "lower", source: "marker", capability: "host_cpu"),
        (id: "marker.raster_batch", unit: "ns", aggregation: "distribution", direction: "lower", source: "marker", capability: "host_cpu"),
        (id: "marker.gpu_upload", unit: "ns", aggregation: "distribution", direction: "lower", source: "marker", capability: "host_cpu"),
        (id: "marker.event_dispatch", unit: "ns", aggregation: "distribution", direction: "lower", source: "marker", capability: "host_cpu"),
    ],
    targets: [
        (id: "table-bench", package: "table-bench", kind: "app", binary: Some("table_bench")),
        (id: "scroll-bench", package: "scroll-bench", kind: "app", binary: Some("scroll_bench")),
        (id: "resize-bench", package: "resize-bench", kind: "app", binary: Some("resize_bench")),
    ],

    // Declared scenario catalog
    scenarios: [
        (
            id: "table.create-10k",
            target: "table-bench",
            description: "Create and lay out a table with 10,000 rows",
            warmup_frames: 30,
            sample_frames: 300,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns", "frame.layout_ns", "marker.text_cache"],
            demanded_markers: ["layout_resolve", "text_cache"],
            target_parameters: { "row_count": 10000 },
        ),
        (
            id: "table.append-1k",
            target: "table-bench",
            description: "Append 1,000 rows to the table",
            warmup_frames: 30,
            sample_frames: 300,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns", "frame.layout_ns"],
            demanded_markers: ["layout_resolve", "raster_batch"],
        ),
        (
            id: "table.update-10th",
            target: "table-bench",
            description: "Update every tenth table row",
            warmup_frames: 30,
            sample_frames: 300,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns", "frame.layout_ns"],
            demanded_markers: ["layout_resolve", "raster_batch"],
        ),
        (
            id: "table.swap-1",
            target: "table-bench",
            description: "Swap two table rows",
            warmup_frames: 30,
            sample_frames: 300,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns"],
            demanded_markers: ["layout_resolve"],
            required_actions: ["row_swap"],
        ),
        (
            id: "table.remove-1",
            target: "table-bench",
            description: "Remove one table row",
            warmup_frames: 30,
            sample_frames: 300,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns"],
            demanded_markers: ["layout_resolve"],
        ),
        (
            id: "scroll.virtual",
            target: "scroll-bench",
            description: "Scroll a 100,000-row virtual list",
            warmup_frames: 120,
            sample_frames: 600,
            pacing_hz: 60,
            repetitions: 3,
            timeout_seconds: 900,
            demanded_metrics: ["frame.total_ns", "frame.present_interval_ns"],
            demanded_markers: ["text_cache", "raster_batch", "gpu_upload"],
        ),
        (
            id: "resize.large",
            target: "resize-bench",
            description: "Continuously resize a large window",
            // Resize scenarios self-declare their trajectory
            resize_ramp: Some((
                from: (800, 600),
                to: (3840, 2160),
                duration_secs: 4.0,
            )),
            warmup_frames: 0,
            sample_frames: 576, // 4 seconds @ 144 Hz
            pacing_hz: 144,
            repetitions: 3,
            timeout_seconds: 300,
            demanded_metrics: ["frame.total_ns", "frame.present_interval_ns"],
            demanded_markers: ["gpu_upload", "raster_batch"],
        ),
    ],
)
```

Runner controls (warmup/sample frames, pacing, repetitions, timeout) belong to
each scenario; a second set of global defaults would make the effective values
ambiguous. `metrics` is a top-level registry: each metric declares its ID, unit,
aggregation, direction (`lower` or `higher` is better), source, and required
capability. Scenario
`demanded_metrics` and `demanded_markers` must resolve against these registries.
Target-specific workload inputs are typed values in `target_parameters`, never
environment-variable names. The runner transports them using a private
mechanism; the target owns their interpretation and deterministic workload
execution. The initial transport is `RIODE_BENCH_PARAM_<UPPER_SNAKE_CASE>`,
but this generated variable name is an implementation detail; a target should
consume the declared parameter name/type contract rather than reproduce the
runner's naming logic. `targets` contains package/binary classification only;
scenarios refer to a target by ID.

The current
schema-version-1 manifest is not shape-compatible with this config and must be
rejected with an actionable migration message, not partially deserialized.
Config fingerprints used for comparison are computed from the normalized
effective scenario/runner configuration, excluding presentation-only settings.

Runs are comparable only when scenario ID and typed workload parameters,
effective config fingerprint, target revision/build profile/features, and the
required host/backend/surface facts match. A scenario may explicitly declare
which environment dimensions are required; absent required facts make the run
incomplete or non-comparable, not equivalent to another missing value.

The on-disk run model is versioned independently of the RON config. The current
Fjall schema version 2 remains readable during implementation; the semantic
summary/sample model is introduced as database schema version 3 with an
explicit migration or export-and-recreate path. Never reinterpret schema-2
records as semantic-marker measurements. Per-run metadata schema 3 adds typed
target parameters plus demanded marker and metric IDs; schema 2 remains readable
but lacks these declarations. A schema-3 run also persists an available/unavailable status
for each demanded marker so a valid measured zero is distinct from a missing
probe.

---

## 4. CLI Interface & Syntax Reference

```text
USAGE:
    riode-bench <SUBCOMMAND> [PATTERNS...] [OPTIONS]

SUBCOMMANDS:
    run        [scenarios...]       Execute benchmark scenarios (runs all if omitted)
    diff       [scenarios...]       Compare two revisions (default: @current vs @last)
    compare    [scenarios...]       Compare 3+ revisions side-by-side in a matrix table
    show       [scenario]           Inspect absolute metrics of a single recorded revision
    runs                            List recorded runs in the local database
    scenarios                       List all configured scenarios in benchmark.ron
    markers                         List known global semantic markers
    prune                           Remove old benchmark records from local storage

REVISION SYNTAX:
    -l, --left <REV>                Baseline revision (default: @current)
    -r, --right <REV>               Comparison target revision (default: @last)
                                    Accepts:
                                      - Git commit hashes / refs (e.g., HEAD~1, main)
                                      - Jujutsu change IDs / revsets (e.g., zkno, 2e06, @-)
                                      - Relative shortcuts (@last, @7d, @24h, @1m)

FILTERING & PROJECTION OPTIONS:
    [PATTERNS...]                   Positional scenario globs (e.g., "table.*", "scroll.virtual")
    -m, --metric <NAME>             Filter to specific metrics (e.g., p95, p99, ttfr, wall, rss)
        --marker <NAME>             Filter to specific semantic markers (e.g., text_cache)
        --regressions-only          Hide unchanged or improved metrics; display only regressions

ENVIRONMENT & COMPARABILITY OPTIONS:
        --strict-env                Enforce identical GPU, OS, scale factor (default: true)
        --exploratory               Permit comparing differing environments (prints warning)
        --device <BACKEND>          Select specific backend run (e.g., metal, vulkan)

OUTPUT & CI OPTIONS:
        --threshold <FLOAT>         Override critical regression threshold percentage
        --fail-on-regression        Exit with status code 1 if any critical threshold is breached
        --format <text|json|md>     Output format (default: text)
        --color <auto|always|never> Terminal color control

RUN OVERRIDES:
        --quick, --smoke            Run 1 repetition with minimal sample count for fast debugging
        --tag <LABEL>               Attach a human-readable tag to recorded run
```

---

## 5. Human Terminal Interface (TUI Mockups)

### 5.1 Global Diff Overview (`riode-bench diff -r zkno`)
Running `diff` without scenario arguments evaluates the intersection of all common scenarios between revisions. It prints an aggregated executive overview covering lifecycle, global markers, primary scenario metrics, and hardware footprint.

```text
Benchmark Diff: zkno (main) -> @current (dirty)
Scenarios in common: 14 | Mismatched/Ignored: 2
Environment: Apple M4 Max (16 Cores) | 5K @ 144Hz | Metal (Strict Match: OK)
Thresholds:  Noticeable: ±2.0% (▲/▼) | Critical: ±5.0% (▲▲/▼▼)

1. Global Lifecycle & Frame Timing (Mean across 14 scenarios)
─────────────────────────────────────────────────────────────────────────────────────────────
Metric                               Left (zkno)         Right (@curr)       Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
Window Appears (OS map)                  38.2 ms               38.5 ms       ~  +0.78%
Visual Jumps / Settle                    11.4 ms                6.1 ms       ▼▼ -46.49% (improved)
Time-To-First-Render (TTFR)             142.0 ms              141.5 ms       ~  -0.35%
Time-To-Ready (Interactive)             189.5 ms              188.1 ms       ~  -0.73%
First 60-Frame Mean                      7.10 ms               7.48 ms       ▲▲  +5.35% (REGRESSION)
Steady-State 600-Frame Mean              6.94 ms               6.95 ms       ~  +0.14%

2. Global Semantic Markers (Aggregated host CPU time)
─────────────────────────────────────────────────────────────────────────────────────────────
Marker                               Left (zkno)         Right (@curr)       Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
markers.text_cache                       4.82 ms               2.10 ms       ▼▼ -56.43% (improved)
markers.layout_resolve                   6.12 ms               6.48 ms       ▲▲  +5.88% (REGRESSION)
markers.raster_batch                     2.40 ms               2.42 ms       ~  +0.83%
markers.gpu_upload                       1.05 ms               1.12 ms       ▲▲  +6.66% (REGRESSION)

3. Scenario Summary (Primary Metrics)
─────────────────────────────────────────────────────────────────────────────────────────────
Scenario ID                   Primary Metric       Left (zkno)    Right (@curr)   Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
table.create-10k              Wall Time               14.20 ms         13.41 ms   ▼▼  -5.56%
table.append-1k               Wall Time                1.82 ms          1.80 ms   ~  -1.09%
table.update-10th             Wall Time                0.91 ms          1.15 ms   ▲▲ +26.37%
table.swap-1                  Wall Time                0.12 ms          0.11 ms   ▼▼  -8.33%
table.remove-1                Wall Time                0.09 ms          0.09 ms   ~   0.00%
scroll.virtual                Scroll p99               7.87 ms          7.90 ms   ~  +0.38%
resize.large                  Mean FPS              138.40 fps       143.10 fps   ▲   +3.39%

4. Global System Footprint
─────────────────────────────────────────────────────────────────────────────────────────────
Peak RSS Memory                        124.5 MiB             123.8 MiB       ~  -0.56%
Workload CPU (User / Sys)          0.92s / 0.12s         0.90s / 0.12s       ~  -2.17%
GPU Utilization (Mean)                     19.2%                 20.5%       ▲▲  +6.77% (REGRESSION)
─────────────────────────────────────────────────────────────────────────────────────────────
OVERALL: 4 CRITICAL REGRESSIONS detected (> +5.0% cost increase)
```

---

### 5.2 Scenario Drill-Down (`riode-bench diff scroll.virtual -r zkno`)
Targeting a single scenario filters out unrelated aggregates and reveals full statistical distributions, frame pacing percentiles, and scenario-specific markers.

```text
Scenario Diff: scroll.virtual
Comparing: zkno (main) -> @current (dirty)
Config: 100,000 synthetic rows, 600 scroll steps @ 144Hz

1. Latency & Pacing Distribution
─────────────────────────────────────────────────────────────────────────────────────────────
Metric                               Left (zkno)         Right (@curr)       Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
Time-To-First-Render (TTFR)             155.1 ms              152.0 ms       ~  -1.99%
First 60-Frame Mean                      7.02 ms               7.01 ms       ~  -0.14%
Steady Scroll p50                        6.95 ms               6.95 ms       ~   0.00%
Steady Scroll p95                        7.15 ms               7.14 ms       ~  -0.13%
Steady Scroll p99                        7.87 ms               7.92 ms       ~  +0.63%
Max Frame Latency                       13.88 ms             11.20 ms        ▼▼ -19.30% (improved)
Dropped Frames (> 11.1ms)                      2                     0       ▼▼ -100.0%

2. Demanded Semantic Markers (Scenario Host Time)
─────────────────────────────────────────────────────────────────────────────────────────────
Marker                               Left (zkno)         Right (@curr)       Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
markers.text_cache (p95)                 0.18 ms               0.08 ms       ▼▼ -55.55%
markers.layout_resolve (p95)             1.42 ms               1.47 ms       ▲   +3.52% (noticeable)
markers.raster_batch (p95)               0.98 ms               0.99 ms       ~  +1.02%
markers.gpu_upload (p95)                 0.45 ms               0.46 ms       ~  +2.22%

3. Resource Footprint
─────────────────────────────────────────────────────────────────────────────────────────────
Peak RSS Memory                        118.2 MiB             118.0 MiB       ~  -0.16%
GPU Utilization                            14.2%                 14.1%       ~  -0.70%
─────────────────────────────────────────────────────────────────────────────────────────────
Result: OK (0 critical regressions)
```

---

### 5.3 Dedicated Resize Scenario (`riode-bench diff resize.large -r @last`)
Resize performance is inspected through a dedicated scenario measuring framerate consistency, frame spikes, and surface reallocations during dynamic window resizing.

```text
Scenario Diff: resize.large
Comparing: @last -> @current (dirty)
Workload: 800x600 -> 3840x2160 continuous linear ramp over 4.0s @ 144Hz

─────────────────────────────────────────────────────────────────────────────────────────────
Metric                               Left (@last)        Right (@curr)       Deviation
─────────────────────────────────────────────────────────────────────────────────────────────
Render Rate (Mean FPS)                 138.4 fps             143.1 fps       ▲   +3.39% (improved)
Frametime Jitter (StdDev)                1.42 ms               0.82 ms       ▼▼ -42.25% (smoother)
Worst Frame Spike                       19.42 ms               9.12 ms       ▼▼ -53.03% (jitter gone)
Dropped / Lagged Frames                       12                     2       ▼▼ -83.33%
Buffer Surface Reallocations                   8                     8       ~   0.00%
markers.gpu_upload (Sum)                 42.1 ms               28.5 ms       ▼▼ -32.30%
─────────────────────────────────────────────────────────────────────────────────────────────
Result: OK
```

---

### 5.4 Multi-Candidate Comparison (`riode-bench compare ...`)
For competitive bake-offs or side-by-side branch comparisons, `compare` aligns three or more targets in a compact table. Best-in-class values are highlighted with a star (`★`).

```sh
    riode-bench compare scroll.virtual --candidate appkit --candidate gpui --candidate zkno
      --candidate @current --candidate slint --candidate qt6
```

For `diff`, `-l/--left` and `-r/--right` each take exactly one revision
selector. For `compare`, candidates are repeatable `--candidate <REV>` options
(at least three); comma-separated values are not accepted. `@current` means the
current checkout including tracked and untracked changes, and is labeled dirty;
it is not equivalent to its `HEAD` commit.

Metric selectors are qualified IDs (for example `frame.total_ns.p95`,
`marker.layout_resolve.p95`, or `process.rss_peak`), not bare statistic names.
Every metric declares its unit, aggregation, and whether lower or higher is
better. Missing or unsupported values are rendered as unavailable and excluded
from aggregates, never converted to zero. Strict comparison reports exact
incompatible environment/configuration fields; `--exploratory` allows the
comparison but labels it uncontrolled.

```text
Workload: scroll.virtual (100,000 synthetic rows, 600 scroll steps @ 144Hz)
Host: Apple M4 Max (16 Cores), 36 GiB RAM | Display: 5K @ 144Hz

Candidate        First Frame (p50/p95)     Ready Time      Scroll p50/p95        Scroll p99 (Max)      RSS Peak      Binary Size
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
AppKit (Native)   155.1 ms / 165.8 ms       194.3 ms       6.95 ms / 7.15 ms     7.87 ms (13.88 ms)   124.3 MiB        0.5 MiB
GPUI 0.2.2        152.5 ms / 159.6 ms       219.1 ms       6.95 ms / 7.41 ms     8.29 ms ( 8.61 ms)   125.5 MiB        3.8 MiB
Riode (zkno)      148.0 ms / 152.1 ms       189.5 ms       6.95 ms / 7.15 ms     7.87 ms (11.20 ms)   124.5 MiB        4.2 MiB
Riode (@curr)   ★ 141.2 ms / 148.0 ms     ★ 182.4 ms     ★ 6.94 ms / 7.02 ms   ★ 7.41 ms ( 7.92 ms) ★ 112.1 MiB        4.1 MiB
Slint + FemtoVG   190.2 ms / 252.4 ms       295.6 ms       6.95 ms / 7.10 ms    13.82 ms (16.09 ms)   117.6 MiB        9.1 MiB
Qt 6 Widgets      201.8 ms / 236.6 ms       282.2 ms       8.36 ms / 10.03 ms   10.93 ms (11.73 ms)   214.5 MiB       22.1 MiB
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
★ Best performance recorded in class.
```

---

## 6. Deviation Brackets & Exit Code Rules

For each metric, compare the selected summary value using its declared
direction. For cost metrics (durations, frametimes, and memory), the signed
percentage change is `(right - left) / left * 100`; throughput metrics use the
inverse direction. Values within ±2% are stable, values from ±2% through ±5%
are noticeable, and only a cost increase strictly greater than 5% is critical.
An absent or zero left baseline has no percentage delta and cannot trigger the
regression exit code; render it as not comparable. Thresholds apply to the
selected summary statistic, not individual raw samples.

For cost metrics:

| Deviation Range | Symbol | Color | Severity | Exit Code (`--fail-on-regression`) |
| :--- | :--- | :--- | :--- | :--- |
| $\le -5.0\%$ | `▼▼` | Green | Major improvement | `0` |
| $-5.0\% \text{ to } -2.0\%$ | `▼` | Green | Noticeable improvement | `0` |
| $-2.0\% \text{ to } +2.0\%$ | `~` | Gray / Dim | Stable / Within noise floor | `0` |
| $+2.0\% \text{ to } +5.0\%$ | `▲` | Yellow | Noticeable regression warning | `0` |
| $> +5.0\%$ | `▲▲` | Bold Red | **Critical regression** | `1` |

*(For throughput metrics such as FPS, the directional polarity and symbols are automatically inverted).*

The implemented `compare`/`diff` `--fail-on-regression` policy uses the run
median (`p50`) and the manifest's `critical_pct`: only a cost increase strictly
greater than that boundary exits nonzero. A zero baseline is not comparable and
cannot trigger failure; a selected metric missing on either side is an error,
never a zero. Paired-repetition comparisons first take each run's p50, then the
nearest-rank median across those run-level p50s. The option is opt-in; ordinary
comparisons remain descriptive.

For throughput metrics such as FPS, invert the cost direction: increases are
improvements and decreases are regressions. GPU utilization, GPU execution
time, OS window appearance, and binary size are platform/tool-dependent; omit
or mark them unavailable when the source was not collected. Never infer them
from CPU timings.
