# odds.md — the oddities audit's negative findings, 3/5 and above

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see
> `.agents/roadmap-process.md`

The source is `docs/bug-investigations/odds.md`: 60 negative or neutral entries scored out of 5. This
file carries the 2 scoring **3/5 and above**, priority is the score, and the sections are ordered by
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

- [?] 🔒 **The Wayland unsafe `'static` surface target relies on an external lifetime** *(odds 35)* —
  the caller's lifetime is erased to hand the engine a `'static` handle pair, so keeping the surface
  alive is prose. Landed 2026-12-14 as ownership: `ForeignSurface` holds a clone of both wayland
  proxies, so the addresses its accessors hand out cannot be freed while the engine keeps the value —
  the pointer-level `unsafe fn foreign_surface` is gone, and `runner.rs:surface_target` lost its
  `# Safety` with it. **Unverified**: the crate has not compiled since 2026-12-10 (eight errors
  against the current `riode-shared` now, one more than the count recorded there), so neither this
  type nor the poll classifier above has run. What *is* checked is that the change compiles as far
  as the crate's own staleness allows: a throwaway tree reports the same pre-existing errors before
  and after, none from this file.
  - Why: the one `unsafe` edge here, and its failure mode is a use-after-free in the graphics stack.
  - Where: `crates/platforms/riode-platform-wayland/src/foreign_surface.rs` (the guard, and the two
    `borrow_raw` calls its fields justify) and `runner.rs:surface_target`.
  - Gate: the obligation unmissable — a guard type owning the handles — with every caller audited;
    the crate is `exclude`d, so the gate names the manual build, and that build is what has to clear
    the `[?]`.
  - The audit's premise has moved but its subject has not: the `wgpu::SurfaceTarget<'static>` return
    it cited is gone (audit H10 took `wgpu` out of this crate), and the erasure that remains is the
    engine's own `SurfaceHandles: 'static` bound, which exists because wgpu stores the boxed target in
    the surface. So the lifetime cannot be *borrowed* across that boundary, and the only sound shape
    is the one taken here: own what the key names.
