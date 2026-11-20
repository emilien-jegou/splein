# Using the `riode-bench` client API

`riode-bench` can be embedded by an application without invoking the
`riode-bench` command-line runner. The client writes to a local Fjall store and
does not require a service or Tracy.

## Attach the recorder

Add `riode-bench` as a dependency and create the recorder before running the
application:

```rust,ignore
use riode_bench::{BenchExtension, BenchHandle};

let (extension, bench) = BenchExtension::create("benchmarks")?;
let app_bench = bench.clone();

// Install the extension and pass `app_bench` to the target-owned root or
// event handlers that need to mark actions.
App::config()
    .extension(extension)
    .run(move || DemoPage { bench: app_bench.clone() });

// The application has exited; close the scenario and flush the writer.
bench.finish();
```

`BenchExtension::create` records every observed frame until the extension is
dropped. Use `create_bounded` when the application should capture a known
warmup/sample window and request desktop event-loop exit after the final sample.
The runner uses the bounded form, but neither API requires the runner.

## Mark workload boundaries

Keep UI, data, reset logic, and action scheduling in the target application.
Use the handle from target-owned event callbacks:

```rust,ignore
bench.scenario_start("search.filter");
bench.set_metadata("logical_rows", 50_000usize)?;
bench.set_metadata("query_bytes", 8usize)?;

// In the target's filter action callback:
bench.action_start("filter");
apply_filter_and_update_view();
bench.action_end("filter");

bench.scenario_end("search.filter");
```

Action start/end calls can be made from closures by cloning `BenchHandle`.
Events include elapsed monotonic nanoseconds and the most recently observed
engine frame ID. Action duration is CPU/target elapsed time; action-to-next
completed-present latency is separately derived when the backend reports
completed presents. Neither is GPU execution time.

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
