# maio

Concurrent, macro-safe storage backing `.maiodb`.

A high-throughput, multi-process ACID task journal: multiple `rustc` compiler
jobs, `rust-analyzer` workers and `cargo check` instances append concurrently,
guarded by advisory file locks (`fs4`).

The journal holds **one task per call site**. Because an id is derived from the
source's name rather than its bytes (see `maio-core`), re-expanding an untouched
macro appends nothing, and editing an asset refreshes the existing task instead
of adding a second one plus an orphan. `Snapshot::pending` reports a task when
its artifact is missing *or* was baked from different source bytes.

Sources are recorded workspace-relative, so a moved checkout or a second machine
resolves the same journal; `Maiodb::workspace_root` is what callers root those
readings at.

## The suite

| crate | role |
| --- | --- |
| `maio-core` | identity rules, task models, hashing |
| `maio` | this journal: append, replay, snapshot |
| `maio-compiler` | parallel batch baking into artifacts |
| `maio-cli` | `build`, `status`, `ls`, `inspect`, `prune`, `clean` |
| `maio-macro-support` | expansion-time resolution, probing, registration |
| `maio-macros` | `#[derive(TaskSpec)]` |

Licensed under OSL-3.0.
