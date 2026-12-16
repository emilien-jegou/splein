# Benchmark workloads

Target-specific benchmark applications and workload controls live here, not
under `examples/`. Keep ordinary examples free of recorder dependencies and
benchmark environment switches.

Each workload package is a workspace member and owns the minimal UI/data
preparation it measures. Do not copy an example wholesale: expose only the
content and state transitions needed for the measurement. Put workload scenarios,
capture profiles, and reports beside their target (for example
`bench/scroll_demo/defs.ron`); `bench/benchmark.ron` imports those definitions
and holds suite-wide policies. The target package and runnable binary are
resolved from Cargo metadata, not duplicated in a target registry.
Generic recording, persistence, and analysis stay in `crates/bench/riode-bench`.

Scroll workload windows request a fixed size and disable user resizing. A
dedicated resize-ramp scenario is the intentional exception. Recorded surface
geometry is still authoritative because a compositor can override client hints.

The intended controlled runner uses a dedicated Weston session without QEMU.
Prefer Weston directly on the benchmark machine for measurements; a nested
Weston under Hyprland is useful for development and fixed-window experiments,
but adds a parent compositor. Pin the Weston version, output mode/scale, GPU
renderer, and driver on the cloud runner, and verify that WGPU did not fall
back to llvmpipe before accepting a run.

On Hyprland, keep the benchmark window floating and disable rounding so the
compositor does not tile/resize it. The memory benchmark window title starts
with `Forcefloat` for this rule:

```lua
hl.window_rule({ match = { title = "^Forcefloat.*" }, float = true, rounding = 0 })
```

Current workload in `scroll_demo/`:

- deterministic virtual-list frame and scrolling scenarios;
- non-virtual viewport size scaling;
- a viewport resize ramp from 640×480 to 1280×960.

`startup/` also provides steady-state process-memory scenarios: an empty page,
16px and 32px lorem ipsum pages, and a page mixing 12px, 16px, 24px, and 32px
text in the same view. Each uses 120 warmup frames, 600 sampled frames, and
five repetitions. The recorder reports per-run RSS baseline, mean, peak, and
end values; compare these summaries with:

```sh
cargo run -p riode-bench -- run startup.scenario.memory_empty
cargo run -p riode-bench -- run startup.scenario.memory_lorem_16
cargo run -p riode-bench -- run startup.scenario.memory_lorem_32
cargo run -p riode-bench -- run startup.scenario.memory_lorem_mixed
cargo run -p riode-bench -- show startup
```

## The performance workload set

Ten workloads exist to answer a specific question about the frame, each with a baseline arm the others
are read against. None of them times a keyboard or an operating system: the driver is always the frame
clock, so a windowed run and a headless one walk the same sequence. `churn_storm/` is the one that
hands the engine input, and it does so from a per-frame hook rather than from a device — the events are
a burst of a stated size, which is what makes them a workload rather than a user.

| workload | isolates | load knob, and the rungs it climbs | primary reading |
| :-- | :-- | :-- | :-- |
| `proportion/` | what kind of change costs what | rows 500 → 200k, `fill` vs `opacity` vs `h` | `frame.scene_ops` |
| `scale_ladder/` | cost per item as the tree grows | items 500 → 400k, box vs rounded vs text | `frame.triangles`, `frame.scene_ops` |
| `pacing/` | the wake deadline at two refresh rates | paragraphs 250 → 60k, at 60 and 120 Hz, with and without a resize ramp | `frame.present_interval_ns` |
| `edit_latency/` | the cost of one keystroke | rows 1k → 200k, edit at the tail, at the head, and absent | `frame.scene_ops` |
| `cold_arm/` | the cost of a paint state that is not built yet | cards 100 → 20k, state never changes, flips once, churns every frame | `frame.compile_ns`, `frame.compositions` |
| `draw_canvas/` | what a click costs, and which half of it is the queue | one page, three arms: no input, press the shape button, then press a cell in the card it opens | `frame.input_latency_ns`, `action_to_present` |
| `overload/` | fill rate with almost no tree | quads 32 → 4k, the overdraw factor | `frame.triangles` |
| `material_density/` | what a box costs for carrying a shader | boxes 32 → 2k at a fixed covered area, no material vs instanced stage vs layered stage | `frame.draw_calls`, `frame.merged_draws` |
| `stress/` | what a frame does when it is asked for far more than a product would ask | quads 8 → 256, depth 64 → 4k, elements 200 → 6.4k | `frame.total_ns`, `frame.gpu_scene_ns` |
| `scroll_storm/` | what the mounted set is worth when the viewport never stops moving | rows 20k → 5M windowed, 200 → 51k unwindowed | `frame.layout_nodes`, `frame.scene_ops` |
| `churn_storm/` | state changing faster than the frame can present it | pointer events 8 → 1k per frame, rows 100 → 51k, cards 4 → 4k | `frame.input_events`, `frame.dirtied_nodes`, `frame.layers` |

`scroll_storm/` carries five arms rather than one knob, because "what is the mounted set worth" has two
answers that differ by an order of magnitude. `flood` and `restate` are the same page — two thousand rows,
all mounted — with one difference: `flood` changes every row's extent on every frame, `restate` rebuilds
the same list from a clock read that changes nothing. `restate`'s rows carry no paint on purpose: `Chain`
and `ShapeContainer` compare by `Arc::ptr_eq`, so a restated `fill=` builds a new shape and reads as a
change (8 001 dirtied nodes and 680 ms a frame, against 0 and 40.6 ms bare). Reading the two arms together
is what separates the price of a rebuild from the price of a change.

Every one of them is read as a ladder rather than as one shape, because a level on its own says
nothing about a host as noisy as a desktop. `climb` starts the knob cheap, doubles it until a rung
misses its frame budget, and keeps the frontier:

```sh
cargo run -p riode-bench -- climb proportion.scenario.colour
cargo run -p riode-bench -- climbs          # every stored ladder's frontier
```

Warm the workload's own binary before climbing: a rung's `timeout_seconds` covers the `cargo run
--release` the runner launches, compile included, so a cold build reports `could not run` rather than
a frame budget miss. Two commands, in this order:

```sh
cargo build --release -p proportion-bench
cargo run -p riode-bench -- climb proportion.scenario.colour
```

Each rung is an ordinary recorded run, so the evidence is the evidence a `run` leaves — frames, work
counters, samples — plus the level it stopped at. The frontier is the number to trust across
sessions: it is a ratio of what the build can drive, not a duration read off one machine on one
afternoon. Read a rung against its cheaper neighbour, where the `slope` says what the knob costs per
step.

### The measured window

A window closes on either of two bounds, and every uncapped workload declares both:

- `sample_seconds` — how long the measured window runs. This is the window; a frame count alone made
  a cheap level a fifty-millisecond blink, too short to look at and too short to be a sample of
  anything. The window also collects at least twenty frames whatever its duration says, because a
  1.5 s window at 167 ms a frame holds nine samples and a p95 over nine is nearly a maximum.
- `sample_frames` — the ceiling that stops a workload rendering faster than the window can use from
  sampling for longer than the window asked for.

So a run reports the frames it actually recorded, which is why the store validates a count *under*
the cap rather than a count equal to it. A paced workload (`pacing/`) declares both too, and there
the count is what bites: at 60 Hz the 1.5 s window is ninety frames, at 120 Hz a hundred and eighty.

A ladder whose cheapest rung already misses the budget produces no frontier at all, so the start is a
decision per arm rather than per workload: in `proportion/` the three arms measure different work per
row, and 500 rows costs 9.6 ms for `colour`, 39 ms for `opacity` (a composite on every row) and 1.3 ms
for `size`. The declared starts are 500, 100 and 500.

`proportion/` changes the same 32 rows per frame in a tree the ladder grows, so a pass over the whole
tree shows up as a number rather than as noise. `edit_latency/` puts the edit above twenty thousand
unchanged rows for the same reason.

A workload's driver has to be chosen with one fact in mind, and it is not obvious from the name:
`use_frame_steps()` is **per animation quantum, not per frame**. `advance_clock` runs `steps` ×
`tick(step)` over whole 1/120 s quanta and a `Timer` fires once per call, so a ticker fires once per
quantum — the frame trace measured 3 to 12 fires on a 400 ms frame and *zero* on a cheap one. Two
consequences, both measured: a counter-driven step advances by the quantum count, so a modulo-two
oscillation is cancelled on any even frame and the arm reports work on one frame in four; and a
clock-derived offset leaves an uncapped window's frames idle, which is how `tide` once reported a p50 of
0.01 ms. So a step that is a discrete increment per fire is right for a window that moves, and a driver
that must move *every* frame reads the clock and spreads it per row (`flood`). `cold_arm/` keeps the geometry fixed and moves only the paint state, so
`swap - warm` is the price of one cold state and `churn - warm` is the price of never reusing one.

## Recording a run by hand

A ladder is the honest instrument and it is also the slow one: four to five rungs, each a window, each
behind a `cargo run`. When the question is "what does this one rung cost *now*", start the workload
yourself and point it at a store — three seconds instead of minutes, and the run is an ordinary run:
`show`, `validate` and `compare` all read it.

The workload reads the same variables the runner exports, so a hand run is the runner's environment
with the values you choose. `RIODE_BENCH_METRICS` deserves a warning: a run's summary holds the columns
it *demanded*, so declaring a subset leaves a summary of that subset — declare nothing and the run
records every column the recorder knows.

```bash
RIODE_BENCH_SCENARIO=edit_latency.scenario.control \
RIODE_BENCH_STORE=/tmp/bench-store RIODE_BENCH_RUN_ID=hand-1 \
RIODE_BENCH_WARMUP_FRAMES=2 RIODE_BENCH_SAMPLE_FRAMES=200 \
RIODE_BENCH_PACING_HZ=0 RIODE_BENCH_TIMEOUT_SECONDS=10 \
RIODE_BENCH_PARAM_EDIT_ROWS=8000 \
direnv exec . ./target/release/edit_latency_bench

direnv exec . ./target/release/riode-bench show --store /tmp/bench-store run hand-1
```

`RIODE_BENCH_TIMEOUT_SECONDS` is the one a hand run has to supply itself: the runner exports the bound
it is about to enforce, and a run whose metadata has no wall-clock bound is a run `validate` refuses.
The revision, tree state, target triple and compiler are not variables at all — `build.rs` stamps them
into the binary at build time, so a run reports the *build* that measured it rather than whatever the
checkout says when it exits, which is the difference that matters when the binary is stale.

## Work counters, and why they lead

A frame time is a measurement of the machine as much as of the frame: the same workload can differ
by twenty percent between two sessions on a laptop that is also running a compositor, a browser and
a build. The suite therefore reports two kinds of number, and the counted one is the one to believe
when the host is not a measurement instrument:

| metric | what it is |
| :-- | :-- |
| `frame.passes` | render passes the frame opened — the framework's own shader/pass count |
| `frame.draw_calls` | draws actually issued, after merging and instancing |
| `frame.scene_ops` | ops the *scene* asked for, against the draws above |
| `frame.triangles` | geometry the frame submitted, derived from the three vertex counters |
| `frame.uploaded_bytes` | bytes handed to the GPU this frame |
| `frame.compositions` | pipelines created mid-frame, i.e. shader work the frame paid for |
| `frame.merged_draws` | draws the plan absorbed into another draw — what batching bought |
| `frame.culled_draws` | draws the repaint skipped, because the op's clip excluded its geometry |
| `frame.replayed_vertices` | vertices a chunk-cache replay copied back into the live buffers |
| `frame.layers` | isolation layers the frame opened — a layer pair and a composite pass each |
| `frame.cached_chunks` | chunks a replay reused from the previous frame |

The attribution columns are the *attribution* half of the counted ones. A pass count says the frame did
less work; these say what stopped doing it — batching, clipping, or a replay — which is the difference
between a change that landed and a change that moved its work somewhere unmeasured.

Five more columns answer questions a stage duration cannot, and they are the ones the last of the
performance items are written against:

| metric | what it is |
| :-- | :-- |
| `frame.missed_deadline` | 1 when a present landed past the run's own frame budget, 0 when it did not |
| `frame.present_overrun_ns` | how far past that budget it landed |
| `frame.input_events` | events the frame dispatched, of every kind, one handler run each |
| `frame.reconcile_depth` | the deepest level the reconciler recursed to |
| `frame.allocations` | allocations the process made during the frame, and `frame.allocated_bytes` |

The first two are a pair because a tail statistic needs a denominator: the p99 of a *gap* between
presents over a ninety-frame window is one frame, and no run can be judged on it. The *mean* of
`frame.missed_deadline` is the fraction of the window that missed, which is what stays put when the
window does not. Both are absent on a run whose backend cannot measure presents, or whose pace is
unknown — a miss cannot be reported as a zero.

`frame.reconcile_depth` is not a node count. `reconcile` and `reconcile_children` are mutually
recursive, so the depth is the stack a deep tree costs, and a subtree a thousand levels deep overran
the main thread's stack and took the process with it. A rung that aborts reports nothing at all; the
rung below it reports this number, which is how a ladder's frontier becomes a depth.

`frame.allocations` is counted by a global allocator the harness installs, so it is the process's
allocations rather than a stage's. Read it against `frame.allocated_bytes`: a frame that allocates the
same bytes in more allocations is a frame whose working set is in pieces.

Every workload enables the encoder's census in its `main`, because a bench process is the one place
the census's per-op branch belongs to the measurement rather than to the app. `RIODE_CENSUS=0` turns
it off: a run with it on is not comparable with the runs recorded before it existed, and comparing
those is the point of the store.

These are counts, so they are identical on a busy host and an idle one, and a change in them is a
change in work rather than in luck. The durations are still recorded beside them — they say what the
work cost *here*, which is a different question, and p99 of a duration is the only place a stall
shows up at all.

The kernel's own counters are more stable still, and they are measured rather than estimated:

| metric | what it is |
| :-- | :-- |
| `system.pmu_instructions_per_frame` | retired CPU instructions — the CPU work the frame asked for |
| `system.pmu_branches_per_frame` | taken branches — the control-flow shape of that work |
| `system.pmu_cycles_per_frame` | elapsed CPU cycles — the same work at this machine's speed |
| `system.pmu_cache_misses_per_frame` | memory access efficiency — the one that moves when a walk goes strided |

Per *frame*, because a window's length is a property of the scenario and not of the work: 600 frames
and 900 frames of the same scene should report the same instruction count. The counters are opened
**in-process** — four standalone `perf_event_open` counters on this very process (no group, no
multiplexing: an event the PMU has no slot for is the one that goes missing), attached as the last
warmup frame closes so the first measured frame's work is inside the window. Not through the `perf`
tool: `perf stat -p` would have to be the parent of what it measures, and a child attaching to its
parent is refused by `yama/ptrace_scope` even after the sysctl below is loosened. Measuring yourself
is always allowed, so there is exactly one knob.

What the number includes: every thread of the process, because a renderer's frame work is not all on
one thread. That also includes this recorder's writer thread, which serializes each frame — small
beside a frame of real work, and not separable from it without a second event set per thread. Treat
these as "the process's CPU work per frame", not as a profiler's attribution.

Two metadata lines decide whether to believe them. `pmu_status` is the host's answer, recorded once
per run: either `available: hardware counters (instructions,branches,cycles,cache-misses)` or the
exact refusal, which on a default Linux host reads `unavailable: the kernel refuses unprivileged
counters (kernel.perf_event_paranoid is 3): set it to 2 …`. `pmu_measurement` is the window's
answer: `available: 4 of 4 counters over 600 frames`. An unavailable counter is never a zero — set
`kernel.perf_event_paranoid=2` (or run as root) to record them, and read the sentence before reading
a number.

What these counters do *not* say: nothing here is a GPU counter. Shader invocations and primitives
processed would need a vendor profiler (NSight, RGP) or a Vulkan query the renderer does not install;
in this suite the GPU half is the work counters above — triangles submitted, passes opened, draws
issued — which are the framework's own accounting rather than the device's.

Run a named scenario and inspect it through the shared report projection:

```sh
cargo run -p riode-bench -- scenarios
cargo run -p riode-bench -- run scroll.scenario.resize_ramp
cargo run -p riode-bench -- show scroll.report.resize_ramp
```

`record` remains an alias for `run` for compatibility. The default catalog
scenarios use three repetitions; the resize workload takes about 30 seconds of
sample time plus startup and warmup. Compositor behavior may constrain or
coalesce requested intermediate sizes, so inspect the recorded backend facts
before comparing runs.
