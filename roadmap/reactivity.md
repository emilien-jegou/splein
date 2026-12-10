# reactivity.md — ownership and lifetime in the reactive and component layers

What the reactive layer still owes its callers: who owns a component's resources, what a "copy" signal
actually copies, and when a read stops being a dependency.

## p1

Every item here is priority 1: each one is a wrong answer or an unbounded cost that a user meets
before any feature work matters.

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

- [ ] ⚡ [adversarial/A15] **Dependencies stop accumulating** — a dynamic dependency set only grows: a read taken on one
      branch stays subscribed after the branch stops reading it, so an unrelated write re-runs the
      effect.
  - Why: an effect that re-runs on a signal it no longer reads is the difference between a scheduler
    with a work estimate and one with an unbounded one.
  - Where: `crates/core/riode-core/src/reactive/{observer.rs,effect.rs,runtime.rs}`.
  - Gate: an effect that flips a branch stops subscribing to the branch it left — asserted by counting
    re-runs across a write to the abandoned dependency, with the existing cycle tests still green.
  - Source: `adversarial.md` A15.

- [ ] 🧱 [adversarial/A01] **Deferred events carry an engine, not a thread** — a deferred delivery is identified by the
      thread that queued it, so an event deferred on a runtime that is not the one draining it is
      delivered to whichever engine reaches the queue first.
  - Why: the failure is cross-session delivery — the one thing an event boundary exists to prevent.
  - Where: `crates/core/riode-core/src/event/` (the deferred queue), `runtime/frame.rs` (the pump),
    `reactive/ambient.rs` (the engine handle it could carry).
  - Gate: a deferred event queued under one engine is never observed by another, proven with two
    engines on different threads and a probe that asserts each queue drains only its own.
  - Source: `adversarial.md` A01.
