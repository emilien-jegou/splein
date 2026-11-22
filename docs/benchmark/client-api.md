# Benchmark client API

Applications can embed the benchmark recorder without invoking the
`riode-bench` command. The recorder writes to a local Fjall store and does not
require a service or Tracy.

## Attach a bounded recorder

```rust,ignore
use riode_bench::{BenchExtension, Milestone, MilestoneOrigin};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let process_started_at = Instant::now(); // capture as early in main as possible
    let (mut extension, bench) = BenchExtension::create_bounded(
        "benchmarks",
        "search-filter-run",
        "search.filter",
        120, // warmup frames
        600, // measured frames
    )?;
    extension.set_process_started_at(process_started_at);

    let app_bench = bench.clone();
    App::config()
        .extension(extension)
        .run(move || DemoPage {
            bench: app_bench.clone(),
        });

    // After the application exits, flush queued events and finalize the run.
    bench.finish();
    Ok(())
}
```

`create_bounded` marks the named scenario after warmup and requests desktop
event-loop exit after the measured frame window. When used by `riode-bench run`,
the runner supplies the metric, marker, and timeseries demand from the
scenario's capture profile.

## Record workload information

Use metadata for typed facts about the run and counters for numeric,
application-owned observations:

```rust,ignore
bench.set_metadata("logical_rows", 50_000usize)?;
bench.set_metadata("filter_mode", "prefix")?;
bench.counter("visible_rows", 250usize)?;
```

Metadata accepts booleans, signed/unsigned integers, finite floats, and strings.
Counters accept numeric values only. Names are limited to 128 UTF-8 bytes;
strings are limited to 4096 bytes. Custom counters do not extend the built-in
metric registry automatically.

## Measure application actions

For synchronous work, use the scope guard; it closes on scope exit, including
early returns:

```rust,ignore
{
    let _action = bench.action("filter");
    apply_filter_and_update_view();
}
```

For actions that span callbacks or may overlap, use the token API:

```rust,ignore
let token = bench.action_start("load_page");
// Later, possibly in another callback:
bench.action_end(token)?;
```

Tokens distinguish overlapping actions with the same name. Action duration is
elapsed target-side time, not GPU execution. The recorder can also derive
action-end-to-next-successful-present latency when the backend exposes
successful presentation timing.

## Lifecycle milestones

Milestones have one monotonic run-clock origin and must be emitted at most once
in this order:

1. `WindowAppeared`
2. `FirstRender`
3. `VisualSettled`

The extension observes native window visibility and first successful
presentation itself. Clients should not emit duplicates. Emit
`VisualSettled` only when the application has a real settled condition:

```rust,ignore
bench.milestone(Milestone::VisualSettled, MilestoneOrigin::Client)?;
```

If there is no meaningful settled condition, leave that milestone absent.
Frame idleness is not treated as visual stability. Platforms that cannot report
native visibility record an unavailable status rather than an invented
`WindowAppeared` timestamp.

## Treatments

Treatments label a non-overlapping portion of a run with a typed value:

```rust,ignore
bench.treatment_start("update_strategy", "fine")?;
run_fine_grained_update();
bench.treatment_end("update_strategy")?;
```

Every treatment must end before another begins and before the run is finalized.
For comparisons, emit equivalent action sequences and repetition order in each
treatment level; the recorder cannot infer semantic pairing.

## Process-start latency

`system.process_start_to_first_render_ns` is collected only when demanded by the
capture profile. Supply the instant captured at the beginning of `main` with
`set_process_started_at`. The interval ends at the first successful
presentation, excludes Cargo build and pre-`main` loader work, and is recorded
unavailable if the instant was not supplied.

## Completion and validity

- Always call `BenchHandle::finish()` after the app exits. It flushes the
  bounded non-blocking queue and finalizes the run.
- Queue drops are recorded and make validation fail.
- A crash or omitted `finish()` leaves a non-complete run.
- Only demanded metrics and markers are collected by the runner. A demanded
  metric that the backend does not provide is unavailable, not zero.

For metric meanings and backend caveats, see [Built-in metrics and
markers](built-in-metrics.md).
