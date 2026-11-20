# `riode-bench` roadmap

## Purpose

Build a commit-addressed system for measuring Riode performance and comparing
results across revisions. It must explain both **what an operation costs** and
**where that cost is spent**—including reactive processing, layout, glyph work,
component-level rendering, frame cadence, and memory.

The system has three deliberately separate integration layers:

1. **Engine integration:** low-overhead frame, phase, and component-rendering
   metrics emitted by Riode, showing how the frame budget is spent.
2. **Client integration:** an optional public `riode-bench` API for Riode users
   to mark scenarios/actions and associate them with engine measurements.
3. **Runner and analysis:** `riode-bench` tooling drives target applications,
   records built-in and client-marked metrics, and compares runs.

For example, a target application displays and updates its real virtualized
list, and uses the client API to mark that operation. Engine instrumentation
attributes frame and component rendering costs; the runner records and
compares the result. `riode-bench` does not contain a second list
implementation.

## Principles

- Compare exact commits and retain full raw samples.
- Separate event-to-present latency, active CPU work, GPU time, and frame
  cadence. FPS is not the inverse of CPU work duration.
- Retain phase breakdowns and counters so regressions can be localized.
- Compare only equivalent workloads and compatible environment fingerprints
  for regression claims. Label exploratory comparisons explicitly.
- Report distributions and noise, not just a single mean.
- Keep workload-specific UI and deterministic action scripts with the
  application/example they exercise; keep generic collection and analysis in
  `riode-bench`.
- Performance measurements do not decide visual correctness.

---

## 1. Responsibility boundary

| Concern | Engine integration | Client integration | Target app/example | Runner/analyzer |
| :--- | :--- | :--- | :--- | :--- |
| Frame/phase timings and renderer counters | Emits generic measurements, including component-type render costs | Associates measurements where supported | No | Collects, persists, analyzes |
| Label, hover, keystroke, font scenarios | Measures engine work | Marks scenario/action boundaries | Provides real UI and actions | Coordinates runs and gathers samples |
| Filtering and virtualized-list scenarios | Measures frame/component work | Marks operation and optional domain counters | Implements/displays the real UI | Records and checks preconditions |
| Retention/accessibility/A-B setup | Exposes generic counters | Marks treatment | Provides equivalent treatments | Runs paired treatments |
| Environment and commit metadata | Exposes runtime/device metadata | Associates client/runtime identity | Declares scenario metadata | Captures Git/build/host identity |
| Statistical summaries and commit comparisons | No | No | No | Yes |

Targets expose scenarios through a small, stable benchmark-control interface
(for example CLI arguments, a local control socket, or a benchmark feature).
The optional client API marks named scenarios, actions, treatments, and
bounded typed metadata. The runner coordinates deterministic actions and
collection; the target retains ownership of application state and UI.
Prefer fixed data seeds over wall-clock-driven interaction.

### Component-level rendering attribution

Engine instrumentation must expose costs by component type so a user can see
which kinds of components consume the frame budget. Collect useful attribution
such as emitted primitives/vertices, cache activity, encoding/submission work,
and GPU duration when available. Support aggregate low-overhead reporting and
an opt-in detailed mode where per-instance timing is too expensive to collect
continuously. Document attribution boundaries and measurement overhead.

---

## 2. `riode-bench` client integration

The crate is intended for Riode users as well as repository benchmarks. Its
optional, documented client API should allow applications to:

- mark scenario and treatment boundaries;
- mark named actions such as keystrokes, hovers, filters, and updates;
- attach bounded typed metadata and optional domain-specific counters;
- correlate client events with engine frame IDs and component metrics;
- choose collection/output policy without requiring a service or changing
  normal application behavior.

The client API owns scenario semantics, not engine internals. Engine
instrumentation owns generic rendering attribution. The runner is useful for
automation and storage, but must not be required for downstream use of the
client API.

Every Cargo package, example, and benchmarkable target is classified in the
manifest. Classification is not a demand that every crate contain a benchmark:
some crates are covered through consuming applications, some get focused
microbenchmarks, and fixtures may be explicitly not applicable.

---

## 3. Metrics provided by built-in Riode instrumentation

Built-in metrics are generic runtime facts. Each duration has documented
inclusive/exclusive semantics and a phase parent to prevent double counting.
Unavailable values are explicitly absent, never fabricated.

### Frame and phase metrics

| Metric | Unit | Required detail |
| :--- | :--- | :--- |
| Backend-present-call interval | ms | Monotonic interval between successful present-call returns; distinct from CPU work, pacing, display refresh, and physical scanout. |
| FPS | frames/s | Derived from cadence over a window; missed deadlines when refresh/deadline is known. |
| Frame CPU work | ms | Active CPU duration, separately from time blocked or paced. |
| Input/event handling | ms | Event processing where the backend can measure it. |
| Reactive processing | ms | Dependency execution duration, flush/update counts. |
| Layout | ms | Duration, total/recomputed/cached node counts. |
| Spatial and damage | ms | Duration, node counts, damage rectangle count and area. |
| Compile | ms | Duration, chunks and commands emitted/reused, glyph runs, material draws. |
| Chunk traversal/cache | ms | Selection, lookup, replay and miss-emission durations; hit/miss counters. |
| Glyph work | ms | Lookup and rasterization separated where possible; bitmap-cache hits/misses/evictions, glyph counts, atlas bytes/uploads. |
| Image work/cache | ms | Lookup and upload work; hits/misses/evictions/bytes. Async decode wait is a distinct metric if measured. |
| Vertex compare/upload | ms | CPU comparison/preparation duration, bytes and queue-write count. |
| Command encoding | ms | CPU encoding duration and command/pass/draw counts. |
| Queue submit | ms | CPU duration of submission only; not represented as GPU execution time. |
| GPU execution | ms | Timestamp query when supported; otherwise unavailable. |
| Present | ms | Backend presentation handling duration, separate from cadence. |
| RSS | bytes | Baseline, periodic/peak, and end-of-scenario process resident memory with measurement source. |

Existing core timings (reactivity, layout, spatial, compile, raster, present)
should be retained and clarified rather than silently redefined. Renderer
instrumentation should provide more detailed child phases under raster.
`total_ns` is host elapsed time from frame-flow entry through the backend
present call; it excludes the later extension-diagnostics callbacks and any
event-loop pacing/sleep. Phase durations are backend/runtime-reported and need
not be additive across backends. On WGPU, raster time covers host-side surface
acquisition, scene batching, upload calls, command encoding/submission, and the
present call; it does not measure asynchronous GPU execution. WGPU currently
reports zero for the separate `present_ns` field.
The WGPU backend now reports host CPU time for scene-batch construction,
atlas/vertex upload calls, and command encoding plus queue submission as typed
per-frame counters. Upload/submit durations end when the CPU call returns; they
are neither transfer-completion nor GPU-execution times. GPU timestamps remain
unavailable. These timers are enabled while `BenchExtension` is active and are
absent otherwise; the renderer performs only one atomic flag read per frame on
the disabled path.

### Built-in counters

At minimum, expose relevant per-frame counters for chunk/glyph/image cache
hits, misses and evictions; emitted/replayed commands and vertices; glyphs
rasterized; atlas and vertex bytes uploaded; damage rects/area; layers, passes
and draws; and nodes laid out or recomputed. Counters must state whether they
are per-frame deltas or cumulative snapshots.

Built-in collection must be cheap when recording is disabled. Recording paths
must not block the render thread; bounded asynchronous delivery reports dropped
records so an incomplete run cannot pass validation.

---

## 4. Workloads measured by `riode-bench`

These are end-to-end benchmark scenarios, not widgets or implementations in
the `riode-bench` crate. A target application supplies the real UI, data,
scenario setup, and deterministic action hooks. The runner measures action
latency and associates it with built-in per-frame metrics.

| Requested metric | Scenario the target provides | What the tool records |
| :--- | :--- | :--- |
| Single-label update latency | Change one label in a large UI | Action-to-present and action CPU latency, total labels/glyphs, affected nodes and phase breakdown |
| Hover update latency | Pointer enter/leave on a known target; optionally a miss path | Input-to-present latency, hit-test/reactive/layout/damage costs |
| Keystroke update latency | Fixed text-input sequence at declared text lengths | Per-key and sequence latency, text size, glyph/cache and phase metrics |
| Equal-value write latency | Repeat equal writes, with changed writes as a control | Write-call latency and downstream work/elision |
| Font-size update latency | Change font size on one label, visible group, or large group | Event-to-present latency, affected labels/glyphs, warm/cold glyph-cache context |
| Filtering latency | Filter deterministic data and update the displayed results | End-to-end latency including target-side filtering and UI creation/reconciliation |
| Virtualized-list update latency | Update list data while only viewport rows are instantiated | Latency, logical/visible/realized rows, created/reused/removed rows |
| Virtualized-list filtering latency | Filter the same deterministic data in the real virtualized UI | Filter and visible-window update latency, counts and phase breakdown |
| Update scalability | Repeat an equivalent update at multiple data sizes | Raw curve and fitted ms/1,000 rows with residuals |
| Fine-grained vs coarse-grained update cost | Equivalent treatments in the target, changing the same logical data | Paired raw distributions and coarse/fine ratio |
| Retention performance | Equivalent retained-subtree and rebuild treatments | Paired latency and phase deltas, retained/rebuilt counts |
| Accessibility overhead | Same scenario with accessibility enabled and disabled | Paired absolute/percentage latency and phase deltas, accessibility node/event counts |
| Resident memory usage | Run declared large-scene scenarios and controlled idle points | Baseline, peak, and end RSS tied to scenario size and treatment |

The tool does not assume that every target supports every scenario. The
manifest records support, target-provided controls, parameters, and required
preconditions. A virtualized-list result is invalid if its declared realized
row count is absent or grows with total logical rows contrary to that
scenario's contract.

Scalability records every size point. A fitted slope is a useful summary, not
a replacement for the raw curve or evidence that behavior is linear.

---

## 5. Workload and target contract

A versioned manifest describes benchmark IDs and maps each to an application,
example, binary or microbenchmark. Each entry declares:

- stable ID, target and scenario name;
- whether it is an app scenario, library microbenchmark, build-only target, or
  not applicable;
- target control mechanism and supported actions;
- parameters, deterministic seed, reset procedure and data-size ladder;
- warmup, repetitions, sample duration, timeout and expected action/frame
  counts;
- renderer/backend, surface or headless mode, resolution, scale and pacing;
- required built-in metrics/counters and target-specific validation fields.

The target control contract should be small and loosely coupled. The runner
starts/resets a scenario and receives action markers (start/end or named
events); the target keeps ownership of application state and UI construction.
Do not couple generic runtime crates to example-specific types.

---

## 6. Recording format and commit identity

Each logical recording contains:

- run metadata: schema/version, exact source/build/host/configuration metadata;
- raw per-frame built-in metrics;
- scenario actions, typed metadata/counters, timestamps and associated frame IDs;
- reproducible derived statistics and validation status;

### Recommended local storage: Fjall

Use Fjall 3 as the canonical local run store rather than keeping an indefinitely
growing collection of JSONL files. The current JSONL format remains useful as
an interchange/debug export, but is not the recommended long-term storage
backend: each frame repeats field names and punctuation, and the directory
layout offers no run catalog, retention policy, or indexed lookup. Keep the
RON manifest as configuration; it is separate from the run-record storage
format.

Follow the proven layout in `~/projects/kiode-files/crates/kiode-files-store`
and `~/projects/kiode-share/crates/kiode-share-store`:

- one benchmark database root, with named `meta`, `runs`, `frames`, `events`,
  and optionally `summaries` keyspaces;
- schema-versioned run metadata and a migration path; reject databases newer
  than the running tool understands;
- ordered, versioned binary keys and values; namespace samples by run ID and
  scenario, and retain a monotonically increasing sample/frame sequence;
- bounded frame chunks (rather than a database key per individual metric or
  one unbounded value per whole run), so writes are batched and queries can
  read a range without loading every run;
- LZ4 data-block compression for the repetitive sample keyspaces, with
  metadata/index keyspaces uncompressed where that is useful. Fjall 3 exposes
  `None` and LZ4 compression in the referenced integrations; do not promise
  Zstd without verifying the selected Fjall version;
- a single background writer fed by the existing bounded non-blocking
  recorder queue. Batch writes; report queue drops and persistence failures,
  and never block the frame/render thread on database I/O;
- explicit run lifecycle (`recording`, `complete`, `incomplete/failed`).
  Finalize summary and completion state only after samples/events are flushed;
  a crash must leave a run that can be diagnosed but cannot pass validation as
  complete;
- retain raw samples as the source of truth; summaries are rebuildable. Add
  listing, lookup, retention/prune, and export commands. JSON/CSV exports
  should be streamed so large runs do not need to be loaded fully in memory.

Fjall should be the local persistence layer, not the public interchange
contract: `export` must produce portable JSON/CSV, and comparison should read
through a storage abstraction so an exported or future remote run can still be
analyzed. Do not add a second authoritative copy of every sample in JSONL by
default; optionally offer a streaming JSONL export for debugging or archival.

Before settling the binary codec, measure representative runs with the actual
frame/event schema. Compare JSONL size and write throughput against encoded
frame chunks in Fjall with LZ4, including recorder CPU, p95/p99 enqueue-to-disk
latency, dropped records, database reopen/recovery behavior, and query/export
cost. The benchmark itself must not perturb the measured frame path. Verify
the selected Fjall release's MSRV and API against the workspace toolchain.

Record at least:

- full Git SHA, branch/ref, dirty-tree flag and dirty diff hash;
- Cargo.lock hash, rustc version, target triple, profile, features and build
  command;
- OS/kernel, CPU model/topology, memory and power/governor data when available;
- renderer, adapter/device/driver, software-renderer status, resolution, scale,
  refresh/pacing mode and GPU timestamp support;
- benchmark-manifest and record-schema versions, scenario ID/parameters,
  random seed, warmup/repetitions and dropped-record count.

The SHA is the version identity. Dirty runs may be recorded for development but
must be visibly non-commit runs and cannot silently become canonical baselines.
Comparisons must show both identities and reject incompatible scenarios,
schema versions or configurations unless explicitly requested as exploratory.

---

## 7. `riode-bench` CLI and analysis

The `riode-bench` package owns the public client integration plus generic
orchestration, validation, persistence and analysis—not application workloads.

Expected commands:

- `list` — show classified targets and supported scenarios;
- `record <id|all>` — build/run targets, warm up, collect samples and write
  runs to the local store;
- `runs` — list run IDs and lifecycle state in the local store;
- `prune --keep <n>` — dry-run removal of older completed runs; `--apply`
  performs the deletions. Recording/incomplete runs are never auto-pruned;
- `compare <baseline> <candidate>` — compare compatible recordings;
- `compare-repeated --baseline <all baseline runs> --candidate <all candidate runs>`
  — pair complete independent repetition groups by recorded index and bootstrap
  candidate-minus-baseline deltas across per-run frame, counter, action, and
  action-to-present medians. Use one workload and size per group; it reports a
  descriptive noise-floor label, not a regression gate.
- `scale --size-metadata <field> <run> <run> ...` — fit a latency-versus-size
  curve from validated, compatible recordings;
- `compare --ref <git-ref> <scenario>` — build and record a reference and
  candidate in isolated worktrees/target directories on the same host;
- `validate <run-id>` — check metadata, samples, dropped records and target
  preconditions;
- `export <run>` — export JSON/CSV for external analysis.

Analysis reports:

- p50/p90/p95/p99, mean, minimum, maximum, sample count and uncertainty for
  latency and phase metrics;
- action-to-present and active CPU work separately;
- FPS/cadence distributions and missed deadlines separately from CPU duration;
- phase breakdown/share, counters, absolute delta and percentage delta;
- paired treatment ratios, scalability curves/slopes/residuals and RSS;
- regression ranking with a configurable noise floor and validity warnings.

Retain raw samples so all summaries can be recomputed. A change smaller than
run-to-run noise is inconclusive, not a win. Reports must never treat queue
submission time as GPU time.

---

## 8. Stages and acceptance criteria

**Implementation status (2026-11-20):** Stage A package and runnable-target
classification is implemented in versioned `benchmark.ron`; `riode-bench audit`
confirms coverage of all workspace packages and runnable Cargo targets.
Recorder-owned launch controls and per-scenario target environment controls are
now explicit; lifecycle behavior remains owned by each application.
Stages B/C have an initial slice: frame phase/layout/compile diagnostics,
WGPU upload/cache/vertex counters, and an async client API for scenario/action
markers, non-overlapping treatment boundaries, plus typed bounded
metadata/domain counters. Opt-in named component body-build attribution reports
inclusive calls/total/max CPU time per component type; it does not attribute
layout, scene emission, rasterization, or GPU work to components. Stage D has a
`record scroll-demo` launcher, bounded warmup/sample
capture, and `validate`. Runs use a schema-versioned Fjall 3 store with
LZ4-compressed postcard frame/event chunks and JSON metadata/summaries; JSON
and CSV remain export formats. The current run-store schema is version 2 and
migrates version-1 event chunks. Validation and exports consume one chunk at a
time. Comparison scans chunks once per metric and retains only that metric's
sample vectors for bootstrap analysis, trading additional store reads for a
smaller memory footprint than loading all fields for all frames.
Its manifest currently requests 60 Hz pacing, 120 warmup and 600 measured frames;
the app exits after the last sample. Run with
`cargo run -p riode-bench -- record scroll-demo`.
`riode-bench compare <baseline> <candidate>` reports p50/p95 deltas for
compatible runs; dirty or incompatible inputs require explicit
`--exploratory`, plus a deterministic 95% circular block-bootstrap interval.
It also reports mean, min/max, and p50/p90/p95/p99 distributions. This ordinary
`compare` interval describes within-run temporal variation, not run-to-run
noise. `compare-repeated` instead treats each run's median as one independent
unit and bootstraps paired run-level deltas. Its interval is only as informative
as the repetition count (three repetitions provide a coarse interval), and it
is not a configured regression gate. The
configurable `--noise-floor-percent` classification is therefore a descriptive
triage label, not a regression gate. Matching numeric client counters are compared by
distribution and within-run bootstrap interval; unmatched counter names are
omitted. Run metadata now captures available kernel, CPU, logical-core, and
total-memory details. WGPU reports an interval between successful backend
present-call returns, distinct from GPU time. True display-refresh cadence,
deterministic reset/action control, GPU
timestamp execution metrics, and renderer-level component attribution (as
distinct from opt-in component-body build timings) remain open. Backend startup
renderer/device/driver/surface facts, pixel dimensions, and scale factor enter
the client metadata stream and participate in compatibility checks.
The recorder also emits per-frame engine counters as typed client counter
events, including invalidation flags/passes, recomputed/cached/boundary layout
nodes, stacking contexts, and unsupported sink primitives. These are available
to counter comparison and event export; they do not add fields to the packed
frame schema.
Matched action markers produce
per-action elapsed-duration and action-end-to-next-successful-backend-present-call
distributions. Action comparisons include p50/p95 and a within-run bootstrap
interval. Action-end-to-present samples are available only when the backend
reports present-call intervals, and are not GPU execution time.
Comparison compatibility
also includes build profile, Cargo lockfile identity, manifest schema/content,
toolchain, workload parameters, and host fingerprints. No stage is accepted
yet. On Linux, bounded recordings sample process RSS from
`/proc/self/status` at the first, every 30th, and final measured frame; the
summary retains baseline, peak, end, and sample count. Other platforms leave
RSS unavailable rather than fabricating a value.

### Current vertical-slice usage

```sh
cargo run -p riode-bench -- list
cargo run -p riode-bench -- audit
cargo run -p riode-bench -- record scroll-demo
cargo run -p riode-bench -- runs
cargo run -p riode-bench -- prune --keep 30
cargo run -p riode-bench -- validate <run-id>
cargo run -p riode-bench -- compare <baseline-id> <candidate-id>
cargo run -p riode-bench -- compare --noise-floor-percent 5 <baseline-id> <candidate-id>
cargo run -p riode-bench -- compare --ref <git-ref> scroll-demo.frame
cargo run -p riode-bench -- compare-repeated --baseline <b1> <b2> <b3> --candidate <c1> <c2> <c3>
cargo run -p riode-bench -- scale --size-metadata virtual_logical_rows <small-run> <medium-run> <large-run>
cargo run -p riode-bench -- export <run-id> --format csv --output frames.csv
cargo run -p riode-bench -- export <run-id> --format events-csv --output events.csv
```

`record` builds and launches the app with `cargo run --locked --release`; run
metadata records the release profile and exact launch command. The bounded
`scroll-demo` workload
closes itself after its measured frame count and prints its run ID. The default
database directory is `$XDG_DATA_HOME/riode/benchmarks`, `%LOCALAPPDATA%/Riode/Benchmarks`
on Windows, or `~/.local/share/riode/benchmarks` when neither variable is set;
override it globally with `--store <path>` (or for recording with
`--output <path>`).
`record <id>` accepts either a target ID (all its declared scenarios) or a
scenario ID (that scenario only). `record all` visits app targets with declared
scenarios in manifest order; targets without scenarios are skipped. Each
declared scenario is recorded as its own run, sequentially in manifest order.
Each scenario's `timeout_seconds` bounds the complete Cargo build-and-run
process; on expiry the child is killed/reaped and the run is marked failed.
Its `repetitions` setting launches independently validated runs for every
size-ladder point, numbered in run metadata; target processes receive
`RIODE_BENCH_REPETITION` and `RIODE_BENCH_REPETITIONS`.
Scenarios may declare additional `environment` entries in `benchmark.ron`;
these values are passed to the target and recorded in run metadata for
comparison. Names use portable uppercase environment-variable syntax, and
recorder-owned `RIODE_BENCH_*` controls cannot be overridden.
`compare --ref` resolves the reference commit, records the same scenario in a
temporary detached worktree, records the current candidate, and compares both
on the same host with separate Cargo target directories. It requires a clean
candidate tree and matching manifest/lockfile unless `--exploratory` is given.
For scenarios with at least three repetitions, it also reports a paired
across-run summary for each size-ladder point.
`export` emits a JSON bundle (metadata, summary, frames, and events) by default,
frame-metrics CSV with `--format csv`, or typed client-event CSV with
`--format events-csv`.
For a client-owned target, register `BenchExtension` with
`AppConfig::extension`, call `scenario_start`/`scenario_end` and
`action_start`/`action_end` on the returned `BenchHandle`, then call `finish`
after the app exits. Treatments can be delimited with
`treatment_start(name, value)`/`treatment_end(name)`; they cannot overlap and
must be balanced for validation. Comparison reports treatment-specific action
distributions and, for exactly two levels, ordinally pairs repeated action
samples to calculate median deltas/ratios and a within-run block-bootstrap
interval. Targets must emit the same action sequence in the same repetition
order for those paired values to be meaningful. `BenchHandle::run_id()`
identifies the generated run.
See [`docs/riode-bench-client.md`](docs/riode-bench-client.md) for downstream
client setup, lifecycle, marker, treatment, and value-limit guidance.
`set_metadata(name, value)` accepts booleans, signed/unsigned integers, finite
floats, or strings; `counter(name, value)` accepts numeric values only. Names
are limited to 128 bytes, strings to 4096 bytes, and values carry the current
frame ID and elapsed timestamp.
The `scroll-demo` target has a mixed frame scenario and a separate fixed-step
virtual-list scrolling scenario. Both attach the 24-row ScrollView, selected
logical virtual row count, auto-scroll driver settings, and virtual-scroll mode
as client metadata so results carry workload dimensions used by the actual UI.
Their RON size ladders record separate 1k, 10k, and 100k-row runs; `scale
--size-metadata virtual_logical_rows ...` analyzes them. The scenario declares
the metadata fields as required; `validate` rejects recordings that omit one.
`scale` reports each run's median, least-squares slope in milliseconds per
1,000 size units, intercept, and residual. It requires two distinct sizes and
does not imply linear behavior outside the measured points.
Raw frames/events are held in bounded, compressed Fjall chunks; the stored
summary records frame/event counts, per-metric distributions, and
backpressure loss. Validation cross-checks summary schema and frame/event
counts against the raw streams.

### Stage A — Inventory and contract

- Inventory packages, examples and runnable targets.
- Classify every target; mark scenario ownership and unsupported cases.
- [x] Let targets pin an explicit Cargo binary/example name; `audit` verifies
  that the selected executable exists in its declared package.
- [x] Classify every workspace Cargo binary/example separately in the manifest;
  `audit` checks the full runnable-target set as well as package coverage.
- [x] Make target controls explicit: scenario RON can pass additional
  environment variables while protecting recorder-owned launch controls.
- [x] Define the RON manifest and target-control contract, record schema, metric
  semantics, and run-validity rules.

**Accept when:** coverage audit has no unclassified target, and an example
scenario can be described without placing its UI implementation in
`riode-bench`.

### Stage B — Engine-level instrumentation

- [x] Clarify existing frame timing boundaries and distinguish backend-present
  call intervals from CPU work and physical display-refresh cadence.
- Add renderer child phases, component-level rendering attribution, and
  required cache/upload/draw counters.
- [x] Add opt-in per-frame named component body-build timings (calls, inclusive
  total, and max); these are client counters and intentionally do not claim
  downstream renderer attribution.
- [x] Export frame-correlated engine diagnostic counters for invalidation,
  layout/cache reuse, compile contexts, and primitives declined by the scene
  sink; these remain distinct from renderer/GPU attribution.
- [x] Add WGPU raster child timings for scene-batch construction,
  upload-call CPU time, and command encode/submit CPU time, explicitly distinct
  from GPU execution.
- [x] Add bounded non-blocking record delivery with dropped-record accounting.
- Keep disabled-path overhead minimal.

**Accept when:** representative runs expose frame-phase costs and useful
component-type render attribution, with documented phase relationships,
counters, cadence, and measurement overhead.

### Stage C — Client-level integration

- [x] Implement the optional public client API for scenario/action markers,
  treatments, and typed metadata/counters.
- [x] Correlate client markers to engine frame IDs without exposing unstable engine
  implementation details.
- [x] Document downstream integration, completion requirements, limits, and
  compatibility boundaries.

**Accept when:** a downstream-style application can mark and report a scenario
without the repository runner or benchmark-specific UI in `riode-bench`.

### Stage D — Recorder

- [x] Implement manifest loading, target launch/control, warmup and sampling.
- [x] Capture backend startup renderer, device/driver, surface/present mode,
  pixel dimensions, scale factor, and software-rendering facts; reject differing
  available facts in comparisons.
- [x] Bound target build/run time with a scenario timeout and persist timeout
  failures as failed runs rather than leaving them apparently recording.
- [x] Allow recording one scenario ID directly, in addition to a target's
  declared scenario set.
- [x] Validate manifest-declared `required_actions` against complete action
  start/end marker pairs in each stored run.
- [x] Record run metadata, Git SHA/dirty identity, frames and client action markers.
- [x] Validate exact sampled-frame completeness, required client metadata and
  actions, size-ladder metadata equality, and well-formed unique precondition
  lists.

**Accept when:** a target scenario produces a reproducible, commit-addressed
run with client markers and engine/component metrics.

### Stage E — Analyzer and comparison

- [x] Implement distributions/uncertainty, phase and counter comparisons,
  scalability and paired-treatment analysis.
- [x] Add repeated-run comparison that pairs independent runs by repetition
  index and estimates uncertainty across per-run medians, separately from
  within-run temporal intervals.
- [x] Add configurable p50 percentage noise-floor classification to frame
  metric comparisons; it is labeled descriptive, not a run-to-run gate.
- [x] Stream structured client events to a typed, escaped CSV export alongside
  frame-metrics CSV and the complete JSON bundle.
- [x] Add readable reports and machine-readable JSON/frame-CSV/event-CSV exports.
- [x] Support same-host reference-vs-candidate recording using isolated
  worktrees and Cargo target directories.

**Accept when:** a known injected phase delta is identified correctly, raw
samples reproduce summaries, and incompatible runs are rejected or clearly
marked exploratory.

### Stage F — Workload coverage

- Add target-owned scenarios for the requested label, hover, text input,
  equal-write, font, filtering, virtualization, granularity, retention and
  accessibility metrics.
- [x] Add a target-owned fixed-step scroll workload for the real virtual list,
  with selected logical size and scroll mode captured in required metadata.
- [x] Add size ladders, independent repetitions, and memory sampling; validate
  that each recorded numeric `size_metadata` value exactly matches the selected
  RON size-ladder point. `scale` accepts repeated points across the configured
  ladder and fits the raw per-run medians together.
- Add representative scroll/render workloads and meaningful crate
  microbenchmarks where they test library code not covered by app scenarios.

**Accept when:** every applicable target has a meaningful scenario or
microbenchmark, and non-applicable targets are explicitly classified.

### Stage G — Regression workflow

- Archive full run data in CI or a configured results store.
- Gate only on stable same-hardware comparisons with statistically meaningful
  changes and an explicit noise threshold.

**Accept when:** reports preserve exact commit/configuration identity and never
use unlike machines as a hard regression comparison.

---

## 9. Results policy

Commit the manifest, schemas, deterministic target-side scenario controls,
`riode-bench` client/runner source, documentation and a small reviewed set of reference
recordings. Store high-volume runs as CI artifacts or in a configured
benchmark-results store. Do not commit anonymous timings,
unbounded developer recordings, or results that cannot be tied to a commit,
machine and workload.

## First milestone

Implement Stage A and a vertical slice for one target (initially `scroll_demo`):
engine-level cadence, phase and component rendering metrics; first
client-level scenario/action markers; and `riode-bench` recording of commit,
host, action and frame data with a basic same-host commit comparison. The
vertical slice validates all integration layers before expanding scenarios.
