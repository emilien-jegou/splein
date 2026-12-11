# Riode Benchmarks: what the tool measures, and when to use it

There is a real benchmark tool in this repository. Before you write a measurement harness of your
own, or quote a number from one, read this. Two instruments exist and they answer different
questions; using the wrong one is how this project has twice recorded a conclusion it had to retract.

| | `riode-bench` | the offscreen censuses in engine tests |
| --- | --- | --- |
| Answers | *is a frame faster* | *why is a frame what it is* |
| Unit | wall-clock ns per frame, per phase | counts: passes, copies, draws, bind groups |
| Build | `--release`, real window, real compositor | debug, headless, offscreen |
| Noise | needs repetitions, medians, percentiles | exact: 4 passes is 4 |
| Home | `crates/bench/riode-bench`, `bench/` | `crates/engines/riode-engine-wgpu/tests/` |

**Decision rule.** If you are claiming a cost changed, measure it with `riode-bench`. If you are
claiming a *mechanism* changed ("one chain serves twelve cards", "the copy is gone"), the census
counts are the evidence, because a wall-clock delta cannot separate mechanisms and an exact count
can. Ideally both: the bench says the frame is faster, the census says why.

Neither instrument ever decides whether something *looks* right. Visual verification is the user's.

## 1. What exists

- `crates/bench/riode-bench/` — the CLI, the in-app recorder, a Fjall store of runs, and the reporting
  and comparison layer. Generic: it knows nothing about any workload.
- `bench/benchmark.ron` — suite policy: schema version, risk thresholds (`noticeable_pct: 2.0`,
  `critical_pct: 5.0`) and `imports: ["**/defs.ron"]`.
- `bench/<workload>/` — one workspace package per workload: a normal Riode app that registers the
  recorder, plus its `defs.ron` (namespaces, markers, capture profiles, reports, scenarios) and
  whatever views and data the measurement needs.
- `bench/README.md` — the runner's host rules. Read it before quoting a number: dedicated Weston
  session, pinned output/scale/GPU/driver, no llvmpipe fallback, and the `Forcefloat` window rule on
  Hyprland. A nested Weston is for development, not for accepting a run.

Current workloads: `scroll_demo` (virtual list frames, fixed-step scrolling, non-virtual
`ScrollView` scaling, viewport resize ramp), `startup` (steady-state RSS scenarios plus the
startup stage breakdown), and `glass` (the heavy-glass frame cost; one repetition by design —
a before/after question is `compare --ref <rev>` with repetitions raised). `riode-bench audit`
resolves all three packages to runnable targets.

## 2. What one frame record carries

`FrameRecord` (`crates/bench/riode-bench/src/recorder.rs`) per frame:

- End-to-end and per-phase wall clock: `total_ns`, `reactivity_ns`, `layout_ns`, `spatial_ns`,
  `compile_ns`, `raster_ns`, `present_ns`, and `present_interval_ns`.
- Engine attribution: `scene_build_ns`, `upload_cpu_ns`, `encode_submit_cpu_ns` — the same three
  numbers the offscreen tables quote, but here they come from a release build of a real frame. The
  recorder switches renderer timing on itself (`set_renderer_timing_enabled(true)`), so a workload
  does not have to.
- Scene shape per frame: `damage_rects`, `chunks`, `cached_chunks`, `commands`, `layers`, glyph and
  image counts, GPU bytes.
- Semantic marker samples, when the scenario demands them (see §4).
- System series: process CPU user/system and utilisation, `process_start_to_first_render_ns`, the
  `startup_*` stage timings, `gpu_utilization_pct`, `process_gpu_bytes`, and RSS baseline/mean/peak
  when a capture profile samples frames periodically.

## 3. Driving it

```bash
cargo run -p riode-bench -- list                    # packages, scenarios, reports
cargo run -p riode-bench -- audit                   # scenarios resolve to runnable Cargo targets
cargo run -p riode-bench -- scenarios               # every scenario and its declared demand
cargo run -p riode-bench -- markers                 # the configured semantic markers
cargo run -p riode-bench -- run scroll.scenario.virtual_scroll
cargo run -p riode-bench -- show scroll.report.frame_attribution
cargo run -p riode-bench -- runs                    # stored run IDs and lifecycle status
cargo run -p riode-bench -- validate <run-id>       # metadata, bounded samples, markers, drops
cargo run -p riode-bench -- compare <baseline> <candidate> --metric frame.total_ns
cargo run -p riode-bench -- compare --ref HEAD~1    # record the baseline from a git/jj revision
cargo run -p riode-bench -- compare-repeated --baseline A B C --candidate D E F
cargo run -p riode-bench -- scale --by-param virtual_logical_rows <run> <run>
cargo run -p riode-bench -- prune --keep 30         # dry run; --apply to delete
```

- Store: `$XDG_DATA_HOME/riode/benchmarks` (falling back to `~/.local/share/riode/benchmarks`).
  `--store` overrides it for the CLI, `RIODE_BENCH_STORE` for the app. `--manifest` points the CLI at
  a different suite than `bench/benchmark.ron`; both are global flags, so they go before the
  subcommand.
- `run` builds the workload with `cargo run --locked --release -p <package>` and passes the scenario
  down through the environment (§5). One scenario at one parameter combination is one run;
  `repetitions` decides how many.
- `compare` and `compare-repeated` refuse incompatible targets, host/toolchain fingerprints or dirty
  trees unless `--exploratory`. `--noise-floor-percent` (default 5) is the threshold below which a
  delta is reported as noise; `--fail-on-regression` turns `critical_pct` into an exit code, which is
  the only way to make a benchmark a gate — and a benchmark should be a gate only on a pinned host.
- `show … --diff @last` and `--json` exist for scripted comparison.

## 4. Markers: the semantic probes

`riode::runtime::Marker` (`crates/core/riode-core/src/runtime/semantic_markers.rs`) is a fixed set of
opt-in, thread-confined scopes: `TextCache`, `ReactiveUpdate`, `LayoutResolve`, `TickerAdvance`,
`PostLayout`, `RasterBatch`, `GlyphRaster`, `GpuUpload`, `EventDispatch`.

- Emission sites already exist: scheduler (reactive, layout), frame (ticker, post-layout),
  `renderer/scene.rs` (`RasterBatch`, `GpuUpload`), `glyph/raster.rs` (`GlyphRaster`),
  `image.rs` (`GpuUpload`), `engine.rs` (`EventDispatch`), text context (`TextCache`). Adding a new
  probe is one `let _probe = riode::runtime::semantic_probe(Marker::X);` at the scope you want, and
  it costs a single relaxed atomic load when nobody demanded it.
- A marker is only collected when a *capture profile* demands it (`markers: [...]` in `defs.ron`) —
  the runner passes the list down as `RIODE_BENCH_MARKERS` and the recorder sets the demand mask.
- Markers are inclusive and independent: they are **not** mutually exclusive phases, so do not sum
  them into a frame total. They name where time goes within a phase you already measured.

## 5. Adding a workload

1. `bench/<name>/Cargo.toml` as a workspace member, and a `main.rs` modelled on
   `bench/scroll_demo/main.rs`: read `RIODE_BENCH_SCENARIO`, `_STORE`, `_RUN_ID`, `_PACING_HZ`,
   `_WARMUP_FRAMES`, `_SAMPLE_FRAMES` (all set by the runner), then
   `riode_bench::BenchExtension::create_bounded(store, run_id, scenario, warmup, samples)`.
2. Hand the extension to the app with `config().extension(extension).fps_limit(pacing_hz)` and keep
   the returned `BenchHandle`. Call `handle.finish()` after `run(...)` returns.
3. Declare what makes the run interpretable with `handle.set_metadata(name, value)` — element counts,
   layout mode, quality tier. A scenario's `required_metadata` list is what makes `compare` refuse a
   run it cannot interpret, so use it.
4. Mark boundaries if the scenario has actions or treatments: `scenario_start/end`, `action(...)` /
   `action_start`/`action_end`, `treatment_start`/`treatment_end`, `milestone(...)`, and
   `handle.counter(name, value)` for a domain-specific per-frame number (a pass count, for instance —
   this is how an exact engine count can ride along inside a bench run).
5. `bench/<name>/defs.ron`: `namespace`, `markers`, `capture_profiles` (which frame metrics, markers
   and system series to keep, and `every_frames` for the periodic ones), `reports` (which scenarios,
   how to group — `scenario`, `scenario_parameters`, `scenario_cohort` — which percentiles), and
   `scenarios` (target package, `capture` profile, `warmup_frames`, `sample_frames`, `pacing_hz`,
   `repetitions`, `timeout_seconds`, `primary_metric`, `parameters` to sweep, `required_metadata`,
   `required_actions`, optional `resize_ramp`).
6. Workload parameters reach the app as `RIODE_BENCH_PARAM_<NAME_UPPER>`; iteration index as
   `RIODE_BENCH_REPETITION` / `_REPETITIONS`. `cargo run -p riode-bench -- audit` before `run`.

## 6. Instrumentation that is *not* the bench

- `set_encode_census_enabled(true)` + `last_encode_census()` (engine): passes begun, pyramid passes,
  copies, effect draws, bind groups created, and the CPU time of each. Test-only in practice — no
  bench workload turns it on yet, and it is the instrument that makes a mechanism claim falsifiable.
- `riode::runtime::frame_trace::event(...)` (engine): per-scissor, per-chunk, per-backdrop-copy
  trace lines, gated by `frame_trace::enabled()`. For "why did this exact draw happen", not for cost.
- `RIODE_REFERENCE=1` (engine): every reuse off — retention, chunk cache, and a full repaint. The
  control arm for any reuse claim. It also disables retained composites *and* repaints everything, so
  a delta against it mixes two effects; say which one you mean.
- `RIODE_SHOW_DAMAGE=1` (demo): tints what the frame repainted. A visual instrument, and the user's
  to look at.
- `tests/workload_baseline.rs` + `tests/workload/{scene,chunks,report}.rs`: the offscreen attribution
  table, with `RIODE_BENCH_CARDS`, `RIODE_BENCH_LAYOUT` (`elements`/`panel`) and `RIODE_BENCH_HOVER`
  (`cycle`/`idle`) as dials. This is where to demonstrate a *count*; it is not a frame-rate verdict,
  and its numbers are a debug build with no GPU time and no present.

## 7. Rules learned the hard way

- A harness that rebuilds its scene every frame cannot measure retention: a retained key carries the
  identity of the paint, and rebuilding destroys it. Model what a UI does — replay unchanged chunks.
- A harness whose chunks are all bounded by the viewport, or all `fresh`, cannot measure damage:
  every rect selects every chunk and every root layer is repainted regardless. Check `chunk.bounds`
  and `chunk.fresh` before believing a partial-frame number.
- Elements closer together than their own reach are one repaint unit. If the surface is small enough
  that neighbouring bounds touch, a "partial" frame is a full frame and the table describes nothing.
- State which arm you measured and why the two arms differ. Reference-vs-default on a scene where
  nothing is retained is a delta between two identical frames, and it looks like evidence.

## 8. When a run freezes

A frozen frame leaves no trace: `RIODE_TRACE_FRAME=1` stops mid-frame, stderr stays empty, and the
process sits at ~100 % of one core with RSS flat. That is a loop, not a leak, a panic or GPU work.
Read the main thread instead of guessing:

```bash
setsid nohup ./target/release/glass_bench >/tmp/run.log 2>&1 </dev/null &   # with the RIODE_BENCH_* env
sleep 10
gdb -p <pid> -batch -nx -ex "thread 1" -ex "bt 25"      # blocked by yama if gdb is not the parent
pkill -9 -x glass_bench
```

`ptrace_scope=1` refuses an attach from an unrelated process, so launch the app *as gdb's child* and
drive gdb through a pty (`script -qc "gdb -nx --args ./target/release/glass_bench" /dev/null`, feeding
`run`, then `\003`, then `bt`): a parent gdb may always attach. gdb's own stack needs
`LD_LIBRARY_PATH` minus the harness `_internal` entry; cargo must not be run that way.
Breakpoints still work in a release build — `nm target/release/libriode_devkit.so` has every symbol,
only line info is missing, so an inlined leaf shows up as its nearest enclosing function. A
`commands … silent … cont … end` block with a counter turns "is it looping" into a measured hit rate,
and `RIODE_TRACE_FRAME=1` up to the last completed stage names the frame that died.

The one freeze found this way — 20 glass cards, dead a second in — was `expand_unclipped_rebuilds`
pushing the same chunk bounds every pass: a `DamageRegion::push` bbox re-derives `right()` as
`x + width` in f32, which can come back one ulp short of the edge it was built from, so the chunk it
just covered was not `contains_rect`-covered and `overlaps` still matched it. Nothing about the card
count, the content-slot pool or the GPU was involved; fractional geometry made it a coin flip.
