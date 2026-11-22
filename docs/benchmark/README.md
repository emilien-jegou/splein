# Riode benchmark module

This guide documents the benchmark module's built-in measurements and the
application-facing recording API.

- [Built-in metrics and markers](built-in-metrics.md): IDs, units, meaning, and
  availability caveats.
- [Client API](client-api.md): attaching the recorder and marking application
  work.

## The three useful terms

- A **scenario** is a configured workload that is recorded, such as
  `scroll.scenario.virtual_scroll`.
- A **report** is a projection over runs from one or more scenarios, such as
  `scroll.report.frame_attribution`.
- A **capture profile** selects which built-in frame metrics, semantic markers,
  and system measurements a scenario requests.

Scenarios and reports are separate catalog entries. Reports name the scenarios
whose runs they analyze; a report can group those results by scenario,
parameters, or cohort.

## Where benchmark definitions live

The suite entry point is `bench/benchmark.ron`. It imports workload definitions
from `bench/**/defs.ron`; each workload file declares a namespace, capture
profiles, scenarios, and reports. Namespaced paths use these forms:

```text
scroll.scenario.<scenario-id>
scroll.report.<report-id>
```

For example:

```sh
cargo run -p riode-bench -- list
cargo run -p riode-bench -- run scroll.scenario.virtual_scroll
cargo run -p riode-bench -- show scroll.scenario.virtual_scroll
cargo run -p riode-bench -- show scroll.report.frame_attribution
```

`show scroll` displays the namespace scorecard and any report highlights
explicitly opted into the overview. `show scroll.stats` selects scenario
statistics only; `show scroll.report` renders the namespace's configured
reports. See [current benchmark setup](../../current-benchmark-setup.md) for the
CLI workflow and [benchmark specification](../../benchmark.md) for the RON
configuration format.

## What is collected

The runner supplies the active capture-profile demand to the client recorder.
Only demanded built-in metrics and markers are collected for the scenario.
Frame and marker metrics are retained as bounded timeseries as well as
distributions; system metrics are collected separately and are not frame
timeseries.

Metric IDs are a closed built-in registry: use the exact IDs documented in
[Built-in metrics and markers](built-in-metrics.md). Application-specific
numeric values can be recorded with `BenchHandle::counter`, but these do not
become new built-in `frame.*`, `marker.*`, or `system.*` IDs.

Durations use nanoseconds in stored data and are formatted into readable units
by the CLI. Missing data remains unavailable; it is not a measured zero.
