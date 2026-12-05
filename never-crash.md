# never-crash.md — what may panic, what may never

Status: policy + open work. Scope: every crate under `crates/`; `examples/`
excluded.

The audit that produced this policy is closed, and its evidence tables have been
removed. What justified each fix now lives where the code is: a module doc or a
comment at the site says why the degradation exists and what it does instead of
panicking (see `reactive/task/pool.rs` on running a job on the caller's thread,
`scene/image.rs` on the transparent 1×1, `elements/scroll/snap.rs` on the
no-crash contract, `dsl/portal_ref.rs` on `claim_declarative`). The design of the
panic boundaries themselves is on the documentation site, under *Panic
boundaries*. What is still not done is §3.

This document is not "no panics". `println!` can panic on a closed pipe and we
keep `println!`. The rule is narrower and it is absolute.

---

## 0. The one rule

> A panic is acceptable only when the condition is **unreachable by
> construction**, or is a **mistake a compiler already had a chance to reject**.
> Everything else — user data, the environment, lifecycle, timing, or an earlier
> failure — must degrade: log once, render less, keep the frame, keep the
> process.

Corollary, because this engine catches panics: **a panic here is not a crash,
it is a frozen window.** That makes a bad panic worse than in a program that
aborts, and it makes a *persistent* bad panic (a corrupted invariant, a poisoned
lock) the worst failure the codebase can produce: the app stays up, renders
nothing, and says nothing.

Preference order for a fix, best first:

1. **Make the failure unrepresentable** — a type that cannot hold the bad state.
2. **Make it a compile error** — a macro rejection, a const assert.
3. **Degrade at the boundary** — log once, render less, keep the frame.
4. **Panic**, only for §2's allowed classes.

---

## 1. Why "the engine catches it" is not permission

The frame is wrapped in `catch_unwind` at every major boundary. Each is cited by the
function that holds the `catch_unwind`, never by line: a citation that moves is a
citation that lies, and these have moved twice.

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

A caught panic costs the frame that was running — the engine keeps the last good
scene — and is narrated **once per distinct failure**, with the location, the
chain and a stack, while the registry counts the repeats:

```
thread 'main' panicked at src/view.rs:88:9:
called `Option::unwrap()` on a `None` value
riode: panic context
  chain   frame > reconcile > Card
  origin  src/view.rs:71:5
  thread  main
```

So a one-shot panic costs one frame and one block. A panic whose *cause survives*
costs a frozen window and one block too — which is the failure mode this document
exists to prevent, and why a silent catch was never the answer: it hides the one
line that makes the freeze diagnosable.

---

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

Every row is cited by **construct**, not by line. The line numbers here had already drifted
once, and a pointer that moves is worse than a name.

One row is gone: "`core_props_mut` on an erased `Element`". That panic no longer exists —
`core_props_mut` moved from `HasCoreProps` to `CoreElement`, which the erased `Element` does
not implement, so `card().m(8)` is now a compile error naming `Element` instead of a frame-time
panic. It is the audit shrinking the way it is supposed to.

### Unacceptable — categorically

1. **A poison-sensitive lock.** A poison state is worse here than in a program
   that aborts: the first caught panic poisons the mutex, and every later frame
   that locks it panics too — so the app stays up, renders nothing, and prints
   only the first failure. `parking_lot::Mutex` / `RwLock` have no poison state
   and `.lock()` returns the guard, so the compiler rejects `.lock().unwrap()`
   outright; do not reintroduce `std::sync::Mutex`.
2. **Environment.** Thread spawn, D-Bus/portal spawn, driver or adapter absence.
   The user cannot fix these from the app, and the app should not die of them.
3. **User, file, or bus data.** Image byte counts, config strings, keymap
   strings, anything parsed at runtime.
4. **Lifecycle and timing.** A signal read at a moment the engine did not choose;
   a renderer or task-pool invariant that a frame ordering can violate.
5. **Render, shaping, and layout hot paths.** A panic there is a frozen frame at
   best, a corrupted cache at worst.
6. **Anything on a path the engine already catches.** That is *precisely* the
   silent-freeze shape: the engine suppresses the message you were counting on.

---

## 3. What is left on the panic path

The engine owns the announcement: a caught panic prints one block, rendered from
the filed incident, and a panic no boundary catches is filed as `uncaught` and
announced by the hook the engine replaced. The design is on the documentation
site. Three consequences of that decision are not implemented:

1. **One rendering of one event.** The call sites still restate a caught panic in
   their own words — `component body panicked (…); mounting blank element`,
   `child reconcile failed (…); mounting blank node`, `frame N panicked (…);
   keeping last good scene`, `present skipped (…)`, and the `set_root` /
   `set_root_at` / `hot_reload` / `input` arms. A boundary should decide the
   aftermath — blank element, keep last scene, skip present — and stop there; if
   a log line is still wanted, it belongs in a sink with structured fields.
2. **The visible surface.** The seam is in: `runtime::panic::PanicSurface` with
   `install_surface` / `placeholder`, called by both component arms, so a failed
   slot mounts whatever the installed surface answers. It defaults to nothing,
   because core cannot draw one: it owns the tree, not the paint, and text arrives
   there as an already-shaped `GlyphRun`. Still to do — the default that makes it
   visible: a debug-mode box in `riode-elements` (component name, message, `where`)
   installed once by the facade. The per-component `fallback` in the macro was
   considered and dropped: the surface gives one global answer, the incident chain
   already names the failed component, and a per-component fallback adds macro
   surface area for a case no user has asked for. The surface callback runs outside
   the component's `Cx`, so an implementation that builds elements must enter a
   scope itself, and must not panic: it would cost the parent too.
3. **The build and test surface.** `assert_no_incidents()` so a swallowed panic
   fails the suite by default, a per-test `RunScope`, an exit summary
   (`riode: 3 distinct failures, 412 total`) for output that has scrolled away,
   and `Incident::report()` for a bug report — `detail` already carries the stack.

**Reopen the format decision if** `thread::current_os_id` (or an equivalent)
stabilises, in which case the head can carry the id std carries; or if a std
release renames the `panicked at …:` shape, in which case `narrate::head` is the
only function to change. Chaining the previous hook for caught panics as well —
the alternative architecture — was considered and rejected: it hands every handled
failure to the app's crash reporter, shows std's now-misleading
`note: RUST_BACKTRACE=1` line, and lets a pre-installed hook that prints nothing
swallow the message entirely.

---

## 4. Audited and allowed — do not "fix" these

- `crates/engines/riode-engine-wgpu/src/context.rs:100–113` returns a helpful
  `Err` ("No Vulkan GPU adapters found…") *before* `adapters.pop().unwrap()`.
- `crates/core/riode-core/src/render/swizzle.rs:7` clamps
  `len = dst.len().min(src.len())` before the `unsafe` AVX2/SSSE3/NEON kernels —
  no out-of-bounds store.
- `crates/core/riode-core/src/input/tracker.rs:141/150` guard `last()`/`first()`
  with a length check.
- `crates/core/riode-core/src/foundation/alignment.rs:123` `.max(1)` on the column
  count, so `cols="0"` cannot reach `step_by(0)` in `layout/wrap.rs`.
- `crates/core/riode-core/src/dsl/reconcile_children.rs` `expect("Child already
  consumed")` and `"diff must cover every new child index"` are the tree's own
  invariants; a violation there means the arena is already corrupt.
- `crates/core/riode-core/src/dsl/axis.rs:182` is const-evaluated: a compile
  error, not a runtime panic.
- `crates/core/riode-core/src/hot_reload/**` (console raw mode, `contract.rs`
  transmutes, cargo invocation). Dev builds only; a panic there is a failed
  reload, not a shipped crash. Exempt **only** while it stays out of release
  paths.
- `RefCell` double borrows are not "panics to remove"; they are the reason for the
  debug tripwire at `engine.rs:618` ("no mutable borrow may be held across the
  frame boundary"). Keep the tripwire, and treat any new `borrow_mut()` held
  across a callback as a §1 failure.

---

## 5. Rules for new code

1. If the input can come from a file, the bus, the OS, a task, a signal, or a
   frame ordering, it may not panic.
2. Shared mutable state uses `parking_lot`, never `std::sync::Mutex`: a poison
   cannot exist, and `.lock().unwrap()` does not compile. Never re-introduce
   `PoisonError`, `unwrap_or_else` on a lock, or an `if let Ok(guard)` that
   silently skips work.
3. To refuse, refuse the **element**: log once, render less, keep the frame.
   `claim_declarative` is the reference implementation.
4. `expect` only for an invariant you can name in the message *and* pin with a
   test.
5. Never panic on a path `catch_unwind` already covers. That is a silent freeze,
   not an error report.
6. Authoring grammars follow the `transition`/`position` model: debug panic,
   release log + fallback. Do not invent a third policy.
7. Every fix gets a test that fails before it. Where the
   degradation is behind `#[cfg(not(debug_assertions))]`, say so in the doc
   comment instead of pretending a test covers it.
8. When in doubt, the release build is the contract. If it cannot degrade, it is
   a compile error, not a runtime panic.
