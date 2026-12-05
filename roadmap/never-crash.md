# never-crash.md — what may panic, what may never

Policy. Scope: every crate under `crates/`; `examples/` is excluded.

This document is not "no panics". `println!` can panic on a closed pipe and we keep `println!`. The
rule is narrower and it is absolute.

The evidence for each existing degradation lives where the code is, not here: a module doc or a
comment at the site says why the degradation exists and what it does instead of panicking (see
`reactive/task/pool.rs` on running a job on the caller's thread, `scene/image.rs` on the
transparent 1×1, `elements/scroll/snap.rs` on the no-crash contract, `dsl/portal_ref.rs` on
`claim_declarative`). The design of the boundaries themselves is on the documentation site under
*Panic boundaries* (`documentation/src/components/sections/52PanicBoundaries.mdx`).

## 1. The one rule

> A panic is acceptable only when the condition is **unreachable by construction**, or is a
> **mistake a compiler already had a chance to reject**. Everything else — user data, the
> environment, lifecycle, timing, or an earlier failure — must degrade: log once, render less, keep
> the frame, keep the process.

Corollary, because this engine catches panics: **a panic here is not a crash, it is a frozen
window.** That makes a bad panic worse than in a program that aborts, and it makes a *persistent*
bad panic (a corrupted invariant, a poisoned lock) the worst failure the codebase can produce: the
app stays up, renders nothing, and says nothing.

Preference order for a fix, best first:

1. **Make the failure unrepresentable** — a type that cannot hold the bad state.
2. **Make it a compile error** — a macro rejection, a const assert.
3. **Degrade at the boundary** — log once, render less, keep the frame.
4. **Panic**, only for §2's allowed classes.

### Why "the engine catches it" is not permission

The frame is wrapped in `catch_unwind` at every major boundary. Each is cited by the function that
holds the `catch_unwind`, never by line: a citation that moves is a citation that lies.

| Boundary | Site |
| :--- | :--- |
| Frame passes (layout, paint, scene) | `runtime/engine.rs` `run_passes` |
| Frame input | `runtime/engine.rs` `frame` |
| Present (the GPU path, outside `frame()`) | `app/runner/frame_flow.rs` `present_one` |
| Task job, on a worker | `reactive/task/pool.rs` (both pools) |
| Reconcile into a slot / replace child | `runtime/engine.rs` `set_root`, `set_root_at`, `drain_hot_reload` |
| Dynamic segment rebuild | `runtime/scheduler.rs` `rebuild_segments` |
| Per-child reconcile | `dsl/reconcile_children.rs` `reconcile_guarded` |
| Component body | `dsl/component.rs` `component_scope`, `component_scope_named` |
| Hook body | `reactive/hooks.rs` `enter_scope` |
| Teardown | `runtime/engine.rs` `Drop` |

A caught panic costs the frame that was running — the engine keeps the last good scene — and is
narrated **once per distinct failure**, with the location, the chain and a stack, while the registry
counts the repeats:

```
thread 'main' panicked at src/view.rs:88:9:
called `Option::unwrap()` on a `None` value
riode: panic context
  chain   frame > reconcile > Card
  origin  src/view.rs:71:5
  thread  main
```

That head line is part of *riode's* block, not std's: while a boundary is on the stack the hook
captures and prints nothing (`runtime/panic/hook.rs` `run`). So with no application hook installed,
**a caught panic prints the riode block and never the standard thread line** — the two are
different appearances on purpose, and neither prints twice. A panic no boundary catches is filed as
`uncaught` and announced by the hook the engine chained, so it keeps std's line and whatever
reporter the app already had.

So a one-shot panic costs one frame and one block. A panic whose *cause survives* costs a frozen
window and one block too — which is the failure mode this document exists to prevent, and why a
silent catch was never the answer: it hides the one line that makes the freeze diagnosable.

## 2. Taxonomy

### Allowed — keep these

| Class | Example in this repo | Why allowed |
| :--- | :--- | :--- |
| Compile-time rejection | `w="bogus"` is a compile error (verified by probe); `dsl/axis.rs` `axis bit` is const-evaluated | The mistake never reaches a running process |
| Infallible by type | `write!` into a `String` (`reactive/scope_identity.rs`) | `fmt::Write` for `String` cannot fail |
| Infallible by the platform | the display-init failure report in `app/runner/mod.rs` | Accepted by design; a closed stderr is not the app's problem |
| Checked immediately before | `input/tracker.rs` `last()`/`first()` `.expect("checked length")`; `runtime/presence_step.rs` `.expect("just checked")` | The invariant is one line up and cannot be expressed in the type |
| Documented safety case | `reactive/runtime.rs` `slot`/`slot_mut` on a stale `SignalId` | Generation validation *is* the memory-safety argument; one branch on a hashing-dominated path |
| Cross-engine / expired signal use | `reactive/ambient.rs` `assert!` and its two siblings | No representable fallback: every alternative is a *wrong value*, not a slower one. Handles carry an epoch, `LAST` is per-thread, and the `assert!` names both |
| Developer-time contract, **inside a caught boundary** | `reactive/hooks.rs` `no_scope`, duplicate keyed hook, hook type changed; `reactive/context.rs` no provider | Each fires inside a component body or element build, so the boundary turns it into a blank node plus one console line. Allowed **only while that boundary holds** — a hook called from a task closure is outside it and panics the task |
| Debug-only panic, release degradation | `anim/transition.rs`, `anim/position.rs`, the `foundation/{sizing,spacing,alignment}` parsers, `riode-input` `keymap.rs`, `riode-elements` `text/mod.rs`, `group/marker_props.rs`, `scroll/snap.rs`, `scene/image.rs` (try) | House policy: a debug build names the typo, a release build logs and picks a safe value |
| Tests, benches, `*_probe.rs` | `anim/scrub.rs`, `layout/frozen.rs`, `glyph/atlas.rs`, `group/*_tests.rs` | Never linked into an app |

Every row is cited by **construct**, not by line. The line numbers here had already drifted once,
and a pointer that moves is worse than a name.

### Unacceptable — categorically

1. **A poison-sensitive lock.** A poison state is worse here than in a program that aborts: the
   first caught panic poisons the mutex, and every later frame that locks it panics too — so the app
   stays up, renders nothing, and prints only the first failure. `parking_lot::Mutex` / `RwLock`
   have no poison state and `.lock()` returns the guard, so the compiler rejects `.lock().unwrap()`
   outright; do not reintroduce `std::sync::Mutex`.
2. **Environment.** Thread spawn, D-Bus/portal spawn, driver or adapter absence. The user cannot
   fix these from the app, and the app should not die of them.
3. **User, file, or bus data.** Image byte counts, config strings, keymap strings, anything parsed
   at runtime.
4. **Lifecycle and timing.** A signal read at a moment the engine did not choose; a renderer or
   task-pool invariant that a frame ordering can violate.
5. **Render, shaping, and layout hot paths.** A panic there is a frozen frame at best, a corrupted
   cache at worst.
6. **Anything on a path the engine already catches.** That is *precisely* the silent-freeze shape:
   the engine suppresses the message you were counting on.

## 5. Rules for new code

1. If the input can come from a file, the bus, the OS, a task, a signal, or a frame ordering, it
   may not panic.
2. Shared mutable state uses `parking_lot`, never `std::sync::Mutex`: a poison cannot exist, and
   `.lock().unwrap()` does not compile. Never re-introduce `PoisonError`, `unwrap_or_else` on a
   lock, or an `if let Ok(guard)` that silently skips work.
3. To refuse, refuse the **element**: log once, render less, keep the frame. `claim_declarative` is
   the reference implementation.
4. `expect` only for an invariant you can name in the message *and* pin with a test.
5. Never panic on a path `catch_unwind` already covers. That is a silent freeze, not an error
   report.
6. Authoring grammars follow the `transition`/`position` model: debug panic, release log + fallback.
   Do not invent a third policy.
7. Every fix gets a test that fails before it. Where the degradation is behind
   `#[cfg(not(debug_assertions))]`, say so in the doc comment instead of pretending a test covers
   it.
8. When in doubt, the release build is the contract. If it cannot degrade, it is a compile error,
   not a runtime panic.

Section numbers are kept as they were because they are cited from outside this file
(`riode-project-lint.ron` cites §2, `Cargo.toml` cites §3.1 for the poison-lock rule now in §2.1).
§3 and §4 held the audit's work list; they are closed and gone.

## Open

- [ ] 🐛 **One rendering of one event** — the boundaries still restate a caught panic in their own
  words on top of the block the engine already printed: `dsl/component.rs:74`
  `component body panicked (…); mounting a panic surface`, `dsl/reconcile_children.rs:207`
  `child reconcile failed (…); mounting blank node`, `runtime/engine.rs:767`
  `frame N panicked (…); keeping last good scene`, `app/runner/frame_flow.rs:63`
  `present skipped (…)`, plus the `set_root` / `set_root_at` / `hot_reload` / `input` arms.
  - Why: two renderings of one event is the duplicated, unstructured narration the incident format
    exists to replace; a boundary should decide the aftermath (blank element, keep last scene, skip
    present) and stop there.
  - Where: the sites above; a structured-field sink if a line is still wanted.
  - Gate: a caught panic prints the incident block once and nothing else — `grep` for `mounting
    blank`, `keeping last good scene`, `present skipped`, `component body panicked` returns nothing.

  ```rust
  // before — one caught panic prints the block once, then the boundary restates the event
  //   riode: component body panicked (Card); mounting a panic surface

  // after — the boundary decides the aftermath (blank element, last scene, skipped present)
  // and returns; the incident block is the only narration
  ```

- [ ] 🐛 **This policy never names the error box** — the decision fell on opt-in, and only two of the
  three places say so. `riode-facade/src/dev.rs:24–38` installs `ErrorBox` for debug builds only
  (`cfg!(debug_assertions)`) and calls it "one line at startup"; `52PanicBoundaries.mdx:30` states
  "blank unless the app installed `riode::dev::install_error_box`"; nothing but that doc example and
  the page's pin calls it. This file — the policy record `riode-lint`'s `panic-site` rule cites —
  never mentions the surface at all, so the archived plan's "the facade installs it once" is
  neither adopted nor refused in writing.
  - Why: the box is the only visible half of the degradation; a reader of this policy cannot tell
    whether a blank slot in a debug build is the design or an oversight.
  - Where: this file, beside the `claim_declarative` reference in the preamble.
  - Gate: one sentence here stating that the surface is opt-in, or a decision to install it from the
    facade — either closes it.
  - Constraints on any implementation: `render` runs while a boundary unwinds a failed component, so
    it must not panic — that would cost the parent too — and it runs outside the component's `Cx`,
    so it must enter its own scope.

- [ ] 📊 **The build and test surface** — none of it exists yet: `assert_no_incidents()` so a swallowed
  panic fails the suite by default, an exit summary (`riode: 3 distinct failures, 412 total`) for
  output that has scrolled away, and `Incident::report()` for a bug report (`detail` already carries
  the stack).
  - Why: an incident nobody reads is a silent freeze with a log line. Without the assert, a test
    suite passes while the component it exercises renders nothing.
  - Where: `runtime/incident/mod.rs`, `runtime/incident/registry.rs`, `runtime/incident/value.rs`.
    `RunScope` is already there (`incident/mod.rs:74`, used at `runtime/engine.rs:666`) and
    `Registry::suppressed()` already counts what was folded away — both are unused by any assertion
    or summary.
  - Gate: a test whose component panics fails with the incident named; the exit summary prints the
    distinct and total counts; `Incident::report()` returns a pasteable report containing the stack.
