# odds.md — the oddities audit's negative findings, 3/5 and above

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see
> `.agents/roadmap-process.md`

The source is `docs/bug-investigations/odds.md`: 60 negative or neutral entries scored out of 5. This
file carries the 7 scoring **3/5 and above**, priority is the score, and the sections are ordered by
it; the 27 below the line are `odds-deferred.md`.

A heading is a triage band, not certainty: the audit's rule is inherited — *finding a source location
is not the same as proving behaviour; verify the cited code and call sites before filing fixes.* Each
`Where` is where the claim was located by grep, and an item's first act is to confirm it still holds
there, because the tree moved after the audit was written.

## 5/5 — negative

- [?] 🐛 **Wayland poll errors become idle timeouts** *(odds 6)* — a poll failure was treated as
  "nothing happened", so a dead connection was retried as if the compositor were quiet. Landed as a
  `Readiness` enum (`Readable`/`Idle`/`Interrupted`/`Failed`) with four classifier tests in
  `runner.rs`; **unverified**: the crate has not compiled since 2026-12-10 (seven errors against the
  current `riode-shared`, the cost recorded in `seams.md`'s excluded-platform item), so neither the
  code nor its tests have run.
  - Why: `EINTR`, a timeout and a terminal error are three outcomes; collapsing them keeps a live
    loop around a dead socket.
  - Where: `crates/platforms/riode-platform-wayland/src/runner.rs:301` (the `libc::poll`), callers at
    `runner.rs:234` and `host.rs:141`.
  - Gate: a wrapper test injecting `EINTR`, a timeout and `EBADF` with three distinct outcomes, the
    terminal one reported rather than iterated.

## 4/5 — negative

- [ ] 🔒 **The Wayland unsafe `'static` surface target relies on an external lifetime** *(odds 35)* —
  the caller's lifetime is erased to hand wgpu a `'static` handle pair, so keeping the surface alive
  is prose.
  - Why: the one `unsafe` edge here, and its failure mode is a use-after-free in the graphics stack.
  - Where: `crates/platforms/riode-platform-wayland/src/surface_target.rs:63`
    (`-> wgpu::SurfaceTarget<'static>`) and its callers in `runner.rs`.
  - Gate: the obligation unmissable — a guard type owning the handles, or a `# Safety` section — with
    every caller audited; the crate is `exclude`d, so the gate names the manual build.

## 3/5 — slightly negative

- [ ] 🐛 **PAM turns invalid C strings into empty strings** *(odds 16)* — a value that is not a valid C
  string becomes `""` at the FFI boundary instead of being rejected.
  - Why: an empty password is a valid-looking value one layer up, so bad config reads as a failed
    login.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs`, `wire.rs` (the conversions).
  - Gate: each conversion with an embedded NUL and with invalid UTF-8, asserting a typed error.
- [ ] 🐛 **Every DDC setter spawns a thread and enumerates monitors** *(odds 24)* — a brightness write
  re-enumerates the bus, so a drag queues behind enumeration.
  - Why: a fixed per-setter cost on the one path a person drags.
  - Where: `crates/toolkit/riode-toolkit-display/src/ddc.rs` (setter, spawn, enumeration).
  - Gate: a measurement over a 30-step drag — one enumeration instead of thirty, no thread per call.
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
