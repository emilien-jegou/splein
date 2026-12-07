# odds.md — the oddities audit's negative findings, 3/5 and above

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see
> `.agents/roadmap-process.md`

The source is `docs/bug-investigations/odds.md`: 60 negative or neutral entries scored out of 5. This
file carries the 32 scoring **3/5 and above**, priority is the score, and the sections are ordered by
it; the 27 below the line are `odds-deferred.md`.

A heading is a triage band, not certainty: the audit's rule is inherited — *finding a source location
is not the same as proving behaviour; verify the cited code and call sites before filing fixes.* Each
`Where` is where the claim was located by grep, and an item's first act is to confirm it still holds
there, because the tree moved after the audit was written.

## 5/5 — strongly negative, a contract broken under failure

- [ ] 🔒 **A store acknowledgement promises crash durability without syncing** *(odds 1)* — a write
  reported durable before the bytes and the directory entry are on the medium is lost by a crash,
  and the caller has already dropped its copy.
  - Why: the one class here whose loss is unrecoverable, promised where nothing can be retried.
  - Where: `crates/maio/maio/src/store.rs`, `journal.rs`; the comparison is
    `crates/maio/maio-compiler/src/artifact/mod.rs:164` (`file.sync_all()`), the one syncing site.
  - Gate: a probe through an injected failing writer, plus a doc line stating what "durable" covers
    (data, metadata, directory) — or the verb renamed to say what it does not.
- [ ] 🔒 **The trash's name check is followed by a replace-capable rename** *(odds 2)* — a check then
  an overwriting rename is a TOCTOU race with an entry on the losing side and no record of it.
  - Why: two trashes, or a trash and a second process, pick the same name.
  - Where: `crates/toolkit/riode-toolkit-xdg/src/trash_path.rs` (the id's contract), `trash.rs` (the
    check and the rename) — the id is opaque now, so read the current door first.
  - Gate: a probe interleaving two trashes on one name asserting neither is replaced; a no-replace
    rename or exclusive claim is the fix, and the gate fails on a plain `fs::rename`.
- [ ] 🔒 **`FileView` writes through a predictable shared temporary path** *(odds 3)* — a temp name
  derived from the target rather than unique lets two writers meet on one path, so a save publishes
  the wrong contents.
  - Why: the path is the identity of the write; predictable means collidable.
  - Where: `crates/toolkit/riode-toolkit-io/src/file_view.rs:124` (the `sync_all`) and the temp-path
    construction above it.
  - Gate: two threads writing distinct contents to one view, asserting the result is exactly one of
    them and the temp name is unique per write.

## 5/5 — negative

- [ ] 🐛 **PAM's conversation box is leaked on startup failure** *(odds 4)* — the conversation handed
  to the start call is not reclaimed on the error branch.
  - Why: bounded by the child's lifetime, so it is a slow drain — on the path taken when something is
    already wrong.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_child.rs`, `pam.rs` (start call, error
    branch), `wire.rs` (ownership).
  - Gate: a forced start failure asserting the box is dropped (a `Drop` counter), or ownership on a
    guard so the branch cannot skip it.
- [ ] 🐛 **Storage reads turn every I/O failure into absence** *(odds 5)* — permission, device and
  missing-file errors all collapse into `None`, so "cannot read" is reported as "no data".
  - Why: absence is an answer the caller acts on — it writes a default over the data it was about.
  - Where: the read helpers swallowing `io::Error` into `Option` in `crates/toolkit/riode-toolkit-io`
    and `riode-toolkit-store` — grep `ErrorKind::NotFound`, `unwrap_or_default`.
  - Gate: `NotFound` and `PermissionDenied` distinguishable at the caller (`io::Result<Option<T>>` or
    a typed absence), default-writing moved to the `NotFound` arm.
- [ ] 🐛 **Wayland poll errors become idle timeouts** *(odds 6)* — a poll failure is treated as
  "nothing happened", so a dead connection is retried as if the compositor were quiet.
  - Why: `EINTR`, a timeout and a terminal error are three outcomes; collapsing them keeps a live
    loop around a dead socket.
  - Where: `crates/platforms/riode-platform-wayland/src/runner.rs:301` (the `libc::poll`), callers at
    `runner.rs:234` and `host.rs:141`.
  - Gate: a wrapper test injecting `EINTR`, a timeout and `EBADF` with three distinct outcomes, the
    terminal one reported rather than iterated.
- [ ] 🐛 **An asset task is marked in-flight before a spawn that can panic** *(odds 7)* — a panicking
  spawn leaves the marker set with no task, and the marker is the retry gate.
  - Why: one skipped cleanup suppresses every later attempt — a permanent no-op a restart clears.
  - Where: the asset dispatch (marker beside `spawn`) — grep `in_flight` in `crates/maio`; task kinds
    in `crates/core/riode-core/src/reactive/task/pool.rs:26`.
  - Gate: a panicking spawn asserting the marker is clear afterwards — a `Drop` guard clears it, or
    it is set inside the task after the spawn succeeds.

## 4/5 — negative

- [ ] 🐛 **Logind availability can stay false after the live signals say otherwise** *(odds 8)* — the
  flag is seeded from a snapshot, and a failed snapshot is not repaired by what follows.
  - Why: consumers gate features on it; a false negative disables a working capability for the
    session.
  - Where: `crates/toolkit/riode-toolkit-system/src/session.rs`, and
    `riode-toolkit-dbus/src/property_group.rs:67` (where a property resolves on the backend thread).
  - Gate: a snapshot failure plus a session signal asserting availability flips true; a terminal bus
    error leaving it false and saying why.
- [ ] 🐛 **A bounded display feed sits behind an unbounded process-output queue** *(odds 9)* — the UI
  keeps N lines; the queue in front of it has no bound.
  - Why: bounding the visible slice is the cheap half, and the producer decides memory.
  - Where: child readers around `crates/core/riode-core/src/hot_reload/builder/mod.rs:62` and any
    `std::process::Command` reader pushing into a channel.
  - Gate: N lines through the reader, occupancy capped with a stated loss policy, the cap named with
    its reason.
- [ ] 🐛 **The JSON config watcher has no cancellation owner** *(odds 10)* — the watch thread's
  lifetime is not tied to the config value's, so reopening config leaks a thread and a descriptor.
  - Why: an unmatched owner outlives its purpose, invisibly.
  - Where: `crates/toolkit/riode-toolkit-io/src/config.rs` and the watcher it wraps,
    `crates/core/riode-core/src/hot_reload/watcher.rs`.
  - Gate: create-and-drop in a loop, thread count returning to baseline.
- [ ] 🐛 **Renderer cache index rebasing uses unchecked arithmetic** *(odds 11)* — the rebase relies on
  invariants it does not check, so a breach targets the wrong geometry instead of failing.
  - Why: a wrong index is a wrong picture with no error, and the frame still renders.
  - Where: `crates/core/riode-core/src/pipeline/compile/context.rs:213`
    (`chunk.rebase_to_local()`), `compile/stacking.rs:140`, the index type under `src/scene/`.
  - Gate: an out-of-range index asserting a checked failure rather than a silent wrong target.
- [ ] 🐛 **The artifact loader accepts bytes beyond the declared payload** *(odds 12)* — a length field
  smaller than the remaining bytes is read without complaint, so concatenated input looks valid.
  - Why: the length is the format's only self-description; unbound, truncated and padded artifacts
    are indistinguishable.
  - Where: `crates/maio/maio-compiler/src/artifact/mod.rs`, the load path beside `:164`.
  - Gate: trailing bytes and truncation each a typed error, plus a recorded decision — extensions
    allowed or refused.
- [ ] 🐛 **An unknown CLI filter silently means "all"** *(odds 13)* — a typo falls through to the
  unfiltered result, so a script reports a superset while believing it asked a question.
  - Why: silent and plausible is the worst pair for automation.
  - Where: `crates/maio/maio-cli/src/args.rs` (parsing), `runner.rs` (application).
  - Gate: an unrecognised filter is a parse error naming the accepted set, the filter a typed enum.
- [ ] 🐛 **PAM ignores a descriptor-inheritance setup failure** *(odds 15)* — the helper's channel is
  set up without checking, so the child can start with no channel.
  - Why: the parent end of a two-process protocol; the failure resurfaces as a cause-less auth
    timeout.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_child.rs` (the command and fd setup),
    `wire.rs` (the channel).
  - Gate: an injected failing fd-setup asserting the child is not spawned, the error typed and the
    child reaped.
- [ ] 🐛 **Publicly mutable scene chunks bypass the methods that maintain their hash** *(odds 17)* —
  `Scene.chunks` is a `pub Vec<SceneChunk>`, so geometry changes without the hash and bounds
  following.
  - Why: the cache keys on that hash, so a chunk edited around the setter is a stale hit the frame
    cannot explain.
  - Where: `crates/core/riode-core/src/scene/scene.rs:10` (`pub chunks`) and the hash-maintaining
    methods beside it.
  - Gate: the field crate-private behind `chunk_mut` (bumping the hash) and a `chunks()` slice, with
    no `.chunks` mutation outside core.
- [ ] 🐛 **Runtime teardown intentionally forgets the remaining closures** *(odds 20)* — leftovers are
  `mem::forget`ed rather than dropped, so anything they hold survives the runtime.
  - Why: it may be the right escape from re-entrant destruction, but "forgotten" is also "leaked" and
    the file should say which leftovers are expected.
  - Where: `crates/core/riode-core/src/reactive/runtime.rs:1145` (`std::mem::forget(leftover)`).
  - Gate: a runtime dropped with a closure holding a counting resource, asserting a known count, plus
    a `debug_assert` that ordinary teardown leaves nothing.
- [ ] 🐛 **The worker pool's job queue is unbounded** *(odds 22)* — a fixed worker count bounds
  concurrency, not backlog; a burst queues without limit.
  - Why: unbounded queues turn a slow consumer into an OOM kill, under load, when reporting is
    hardest.
  - Where: `crates/core/riode-core/src/reactive/task/pool.rs` (queue and submit verb).
  - Gate: N jobs on one worker with a stated policy at the cap (typed refusal, or per-key
    coalescing).
- [ ] 🔒 **The Wayland unsafe `'static` surface target relies on an external lifetime** *(odds 35)* —
  the caller's lifetime is erased to hand wgpu a `'static` handle pair, so keeping the surface alive
  is prose.
  - Why: the one `unsafe` edge here, and its failure mode is a use-after-free in the graphics stack.
  - Where: `crates/platforms/riode-platform-wayland/src/surface_target.rs:63`
    (`-> wgpu::SurfaceTarget<'static>`) and its callers in `runner.rs`.
  - Gate: the obligation unmissable — a guard type owning the handles, or a `# Safety` section — with
    every caller audited; the crate is `exclude`d, so the gate names the manual build.

## 3/5 — slightly negative

- [ ] 🐛 **A task result downcast mismatch disappears silently** *(odds 14)* — a completed job whose
  result type does not match the handle's drops the value and leaves the state pending.
  - Why: an invariant breach becomes a hang with no log line; the cheapest fix in this file.
  - Where: `crates/core/riode-core/src/reactive/task/` (completion path and its `downcast`).
  - Gate: a forced mismatch reporting loudly and resolving as an error rather than staying pending.
- [ ] 🐛 **PAM turns invalid C strings into empty strings** *(odds 16)* — a value that is not a valid C
  string becomes `""` at the FFI boundary instead of being rejected.
  - Why: an empty password is a valid-looking value one layer up, so bad config reads as a failed
    login.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs`, `wire.rs` (the conversions).
  - Gate: each conversion with an embedded NUL and with invalid UTF-8, asserting a typed error.
- [ ] 🧱 **A thread-local "last runtime" makes `Copy` signals context-ambient** *(odds 18)* — a `Copy`
  signal resolves its runtime from a thread-local, so one value means different engines on different
  threads.
  - Why: epoch checks mitigate it, but a value whose meaning depends on the calling thread is how
    "works in the example" happens.
  - Where: `crates/core/riode-core/src/reactive/runtime.rs` (the thread-local and its accessor).
  - Gate: the public usage audited and written down — a documented single-engine contract with a loud
    multi-engine probe, or the owner carried in the value.
- [ ] 🧱 **Manual disposal of `Copy` signals accepts abandoned slots** *(odds 19)* — nothing disposes on
  drop, so a slot whose owner forgot grows for the runtime's life.
  - Why: not automatically a leak, but the rule is spread over every owner instead of being one.
  - Where: `crates/core/riode-core/src/reactive/runtime.rs` (`dispose_subscriber`, slot table),
    `crates/core/riode-core/src/dsl/element.rs:111` (an owner that does dispose).
  - Gate: churn a runtime and assert slot occupancy returns to baseline — or the audit closes and the
    rule is written in the runtime's doc.
- [ ] 🐛 **Observer unwind cleanup can be skipped when the try-borrow fails** *(odds 21)* — the cleanup
  sits behind a `try_borrow_mut` that can fail during unwinding.
  - Why: this path only runs after a panic, so a defect here hides in another defect's aftermath.
  - Where: `crates/core/riode-core/src/reactive/computed.rs:219,243`, `runtime.rs:50`.
  - Gate: a panic inside an observer while the runtime is borrowed, asserting consistent bookkeeping
    after — cleanup that needs no borrow (a queue drained later) is the fix.
- [ ] 🧱 **The pool's startup fallback runs jobs synchronously** *(odds 23)* — when the worker cannot
  start, the job runs on the submitting thread: latency and affinity both change.
  - Why: a reasonable availability intent, and a hidden change of thread for code that assumed a
    worker.
  - Where: `crates/core/riode-core/src/reactive/task/pool.rs:26`.
  - Gate: the fallback forced, the documented behaviour asserted (runs inline, says so once), the
    contract in the pool's doc.
- [ ] 🐛 **Every DDC setter spawns a thread and enumerates monitors** *(odds 24)* — a brightness write
  re-enumerates the bus, so a drag queues behind enumeration.
  - Why: a fixed per-setter cost on the one path a person drags.
  - Where: `crates/toolkit/riode-toolkit-display/src/ddc.rs` (setter, spawn, enumeration).
  - Gate: a measurement over a 30-step drag — one enumeration instead of thirty, no thread per call.
- [ ] 🧱 **The HTTP retry policy classifies by parsing display strings** *(odds 25)* — status and error
  decisions match text the backend is free to reword.
  - Why: a wording change turns a retryable error terminal, silently.
  - Where: `crates/toolkit/riode-toolkit-net/src/middleware.rs` (`verdict`, `retry_after`,
    `parse_http_date`), `client.rs`.
  - Gate: classification onto the typed status, with a status → verdict table no string appears in.
- [ ] 🐛 **The HTTP client discards an invalid base URL** *(odds 26)* — `.base_url(…)` parses lazily, so
  a parse failure becomes "no base URL" and surfaces at the first request.
  - Why: the failure belongs at construction, where the message can name the argument.
  - Where: `crates/toolkit/riode-toolkit-net/src/client.rs:97,113,177` (accessor, field, lazy parse).
  - Gate: the builder returns a `Result` (or holds a parsed `Url`); `base_url("not a url")` fails at
    the call.
- [ ] 🧱 **Asset identity hashes a native path encoding** *(odds 27)* — the key includes OS path bytes,
  so another spelling, or another platform, is another identity.
  - Why: wrong only if portable identity is a promise — settle the contract, then match the key to it.
  - Where: the asset identity builder — grep `hash` beside the spec revision and parameters in
    `crates/maio`.
  - Gate: the contract written down and two spellings resolving to one identity, or a doc line saying
    they deliberately do not.
- [ ] 🧱 **A generic compiler hard-codes image-artifact semantics** *(odds 28)* — image assumptions sit
  inside what presents itself as a general stage.
  - Why: either the abstraction is real and the assumptions are a bug, or the name is wrong.
  - Where: `crates/maio/maio-compiler/src/` (pipeline stages, artifact kind).
  - Gate: the image-only parts named in the type system (an `ImageArtifact` kind) or the module
    documented image-only.
- [ ] 🧭 **AT-SPI registration exposes only a partial surface** *(odds 30)* — a subset of roles and
  relations is registered with nothing telling a client which subset.
  - Why: staged implementation is fine; a client assuming completeness is not.
  - Where: `crates/core/riode-a11y/src/bridge.rs`, `tree.rs` (registration, mapping), `socket.rs`.
  - Gate: the exposed surface enumerated in the bridge's doc, with a probe asserting the registration
    equals it.
- [ ] 🐛 **DNS resolution is not bounded by the connect timeout** *(odds 33)* — the budget starts after
  resolution, so a blocking resolver overruns the promise.
  - Why: a timeout that excludes the slowest step lies, and resolution is where a broken network
    hangs.
  - Where: `crates/toolkit/riode-toolkit-net/src/transport.rs:86` (`.to_socket_addrs()`), the
    `Limits` carrying `connect`.
  - Gate: a resolver blocking past the budget aborting within the total budget with
    `NetError::Timeout { phase }` naming resolution.
- [ ] 🐛 **The TCP transport tries only the first resolved address** *(odds 34)* — a stale AAAA or a
  `::1`/`127.0.0.1` pair fails a host that would connect on the second.
  - Why: the transport either promises happy-eyeballs-class behaviour or says it dials one address.
  - Where: `crates/toolkit/riode-toolkit-net/src/transport.rs:86` (iterator and single connect).
  - Gate: a two-address fixture whose first refuses and second accepts, asserting the exchange
    succeeds.
