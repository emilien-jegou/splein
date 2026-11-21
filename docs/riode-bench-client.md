# Using the `riode-bench` client API

`riode-bench` can be embedded by an application without invoking the
`riode-bench` command-line runner. The client writes to a local Fjall store and
does not require a service or Tracy.

## Attach the recorder

Add `riode-bench` as a dependency and create the recorder before running the
application:

```rust,ignore
use riode_bench::{
    BenchExtension, BenchHandle, Milestone, MilestoneOrigin,
};

let process_started_at = std::time::Instant::now(); // first statement in main
let (mut extension, bench) =
    BenchExtension::create_bounded("benchmarks", "search-filter-run", "search.filter", 120, 600)?;
extension.set_process_started_at(process_started_at);
let app_bench = bench.clone();

// Install the extension and pass `app_bench` to the target-owned root or
// event handlers that need to mark actions.
App::config()
    .extension(extension)
    .run(move || DemoPage { bench: app_bench.clone() });

// The application has exited; flush and finalize the bounded run.
bench.finish();
```

The process-start measurement is emitted only when
`system.process_start_to_first_render_ns` is demanded by the manifest. It
measures main-entry to successful presentation, excluding Cargo build time and
loader work before `main`.

The public client API records a bounded warmup/sample window and requests
desktop event-loop exit after the final sample. The manifest runner additionally
supplies declared marker/metric demand, timeseries limits, and provenance.
Unbounded legacy recording is retired; the stored-run reader remains available
for current schema-3 runs only. Older database schemas and legacy run schemas
are rejected; the client has no migration or export path for historical stores.

## Mark workload boundaries

Keep UI, data, reset logic, and action scheduling in the target application.
Use the handle from target-owned event callbacks:

```rust,ignore
bench.set_metadata("logical_rows", 50_000usize)?;
bench.set_metadata("query_bytes", 8usize)?;

// In the target's filter action callback:
{
    let _action = bench.action("filter");
    apply_filter_and_update_view();
} // action_end is recorded here, including on early return or unwind

```

Scoped `action()` guards can be used from closures by cloning `BenchHandle`.
For work spanning callbacks, `action_start()` returns an opaque `ActionToken`;
pass it to `action_end(token)`. Same-name actions can overlap or finish out of
order without pairing ambiguity.
Events include elapsed monotonic nanoseconds and the most recently observed
engine frame ID. Action duration is CPU/target elapsed time; action-to-next
completed-present latency is separately derived when the backend reports
completed presents. Neither is GPU execution time.

Lifecycle milestones use closed types and one monotonic run clock:

```rust,ignore
bench.milestone(Milestone::WindowAppeared, MilestoneOrigin::Backend)?;
bench.milestone(Milestone::FirstRender, MilestoneOrigin::Engine)?;
bench.milestone(Milestone::VisualSettled, MilestoneOrigin::Client)?;
```

Milestones are one-shot and ordered `WindowAppeared` → `FirstRender` →
`VisualSettled`; their origin is persisted. Emit only after the observable
event has occurred.

Treatments are non-overlapping and must be balanced:

```rust,ignore
bench.treatment_start("update_strategy", "fine")?;
run_fine_grained_update();
bench.treatment_end("update_strategy")?;
```

The analyzer pairs repeated actions by occurrence order for a treatment with
exactly two levels. Emit equivalent action sequences and repetition order in
both treatments; the recorder cannot infer semantic pairing.

## Values, limits, and completion

- `set_metadata(name, value)` accepts booleans, signed/unsigned integers,
  finite floats, and strings.
- `counter(name, value)` accepts numeric values only.
- Names are limited to 128 UTF-8 bytes; strings to 4096 bytes.
- Recording is delivered through a bounded, non-blocking queue. Queue drops
  are retained in the run summary and make the run fail validation.
- Always call `BenchHandle::finish()` after the app exits. It consumes the
  handle, flushes queued records, and finalizes the run; a crash or omitted
  finish leaves a non-complete run that cannot pass validation.

The public handle owns scenario semantics. It intentionally exposes no engine
tree or renderer internals; those are reported through frame diagnostics and
opt-in engine metrics.
