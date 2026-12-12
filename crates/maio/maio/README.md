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

## What an acknowledgement covers

`register` and `complete` return an `Acknowledged`, which states the mode the
store was opened with rather than implying one. `Buffered` is the default: the
record is in the journal file's page cache, which survives a process crash and
not a machine crash. `Synced` — chosen once, with `Maiodb::with_durability` —
`fdatasync`s the data and the file's length before answering.

Neither mode syncs the manifest's *directory*, so a manifest created by the same
write can still vanish with the directory's metadata. That is the one gap in the
promise, it is named here rather than assumed, and a caller that needs it closed
has to sync the directory itself.

## The suite

| crate | role |
| --- | --- |
| `maio-core` | identity rules, task models, hashing |
| `maio` | this journal: append, replay, snapshot |
| `maio-compiler` | parallel batch baking into artifacts |
| `maio-cli` | `build`, `status`, `ls`, `inspect`, `prune`, `clean` |
| `maio-macro-support` | expansion-time resolution, probing, registration |
| `maio-macros` | `#[derive(TaskSpec)]` |

Licensed under Apache-2.0.
