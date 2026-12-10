# reactivity.md — ownership and lifetime in the reactive and component layers

What the reactive layer still owes its callers: who owns a component's resources, what a "copy" signal
actually copies, and when a read stops being a dependency.

## p1

Every item here is priority 1: each one is a wrong answer or an unbounded cost that a user meets
before any feature work matters.

**A01 is refuted 2026-12-10.** The audit read a thread-local pending queue; the correction it asked
for — "own the queue in the engine/session" — is what the tree already does, and it landed earlier in
the session-isolation pass (`595ba307`): `TreeArena` owns an `EventQueue` (`Rc<RefCell<…>>`, so a queue
cannot even be reached from another thread), an `ElementRef::emit` queues into the queue bound to *its*
element, and the frame drains `crate::event::drain(&self.arena)` — its own. So the two engines in the
finding's scenario cannot share entries, and the "whichever engine drains first" delivery it describes
has no path. `tests/deferred_ownership_probe.rs` runs that scenario as written: two engines built from
the same tree (their nodes share index and generation), an event queued from one, and the other
engine's frame reaching first — nothing crosses, the owner's frame delivers exactly once, and an engine
dropped with an event still queued does not surface it in the survivor.

**A15 is fixed 2026-12-10.** The dependency set really did only grow: `track_read` added the reading
observer to every signal it touched and nothing removed it, so an effect that took a different branch
stayed subscribed to the branch it left and every later write to it re-ran an effect that no longer
reads it. An effect's set is now what its *last* run read — `ObserverGuard::push` starts a run by
dropping the effect's recorded sources (`ReactiveRuntime::forget_exhausted_effect`, walking the
reverse index a dispose already walks), and the run's own reads rebuild it. Effects only: a node's
subscriber set is assembled by several pushes per pass — one per rule it evaluates, paint and measure
and so on — so resetting there would delete what a sibling rule had just subscribed.
`reactive/effect_deps_tests.rs` pins both directions: a write to the abandoned branch stops re-running
the effect, a write to the arm it took still does, and an effect that reads one signal and writes
another keeps settling (the shape a set reset breaks first).

What the row below counts is A02 and A10.

- [ ] 🧱 [adversarial/A02] **One owning lifetime for component resources** — teardown is a collection of exceptions: hook
      cells, tickers, post-layout callbacks, task handles, portals and focus stops each have their own
      retirement path, and `drop_instance_subtree_state` reaches the ones it knows about.
  - Why: a resource that is only released because every path remembered it is a leak waiting for the
    next resource kind. `never-crash.md`'s policy and `audit-defensive.md`'s gates are the shape this
    wants: one owner, and a type that makes forgetting impossible.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs` (`drop_instance_subtree_state`),
    `runtime/{tickers,post_layout}.rs`, `reactive/task.rs`, `dsl/portal_registry.rs`,
    `crates/ui/riode-input/src/controller.rs`.
  - Gate: a census probe mounts a subtree that allocates one of each resource kind, unmounts it, and
    asserts every registry is back to its pre-mount size — without naming the five kinds in the test,
    so a sixth kind shows up as a failure to add it to the owner rather than as silence.
  - Source: `adversarial.md` A02 (the audit's evidence is `reactive/hooks.rs`, `runtime/`,
    `dsl/portal_registry.rs`; the item has not been re-verified here since that audit).


- [ ] 🧱 [adversarial/A10] **Copy signals carry their engine** — a copy `Signal` is a value plus an ambient runtime
      lookup, so using one from another thread or another runtime fails at the call site rather than at
      the type.
  - Why: the failure mode is a panic or a silently wrong runtime, and both are far from the mistake.
  - Where: `crates/core/riode-core/src/reactive/signal.rs`, `ambient.rs`, and every `Copy` derive on a
    handle that crosses a boundary (`reactive/task.rs`, `runtime/telemetry.rs`).
  - Gate: a `compile_fail` case per boundary the audit names, plus one probe that a signal keeps
    working after its runtime handle is dropped only if its own `Rc` survives.
  - Source: `adversarial.md` A10.
