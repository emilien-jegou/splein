# maio-core

Domain core of the `maio` asset engine: the `AssetId` identity rules,
strongly typed `AssetTask` definitions, and deterministic BLAKE3 hashing.

Two facts are kept strictly apart:

- **Identity** — an `AssetId` derives from the source's *name* (its
  workspace-relative path, or the bytes for an inline source), the task kind,
  the spec revision, the encoded parameters and the engine version. Editing an
  asset therefore keeps its id: the same task is refreshed, not duplicated.
- **Freshness** — the source's content hash is carried beside the identity and
  compared against the artifact header, which is what tells the baker a re-bake
  is owed. `Snapshot::pending` is defined in those terms.

`TaskSpec::VERSION` is per task kind, so one pipeline can revise its semantics
without invalidating every other pipeline's artifacts. `IDENTITY_SCHEME` covers
the composition itself and invalidates everything by design.

Deliberately decoupled from file I/O and proc-macro machinery: every other
crate in the `maio` suite — including the macro layer — depends on this one and
nothing else.

Licensed under Apache-2.0.
