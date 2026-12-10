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

- [ ] 🧱 [adversarial/A02] **One owning lifetime for component resources** — narrowed 2026-12-10 to the structure it still
      owes. The acceptance instrument now exists and passes: `ReactiveRuntime::census` is one value
      covering every registry the runtime retains (`reactive/census.rs`: signals, effects, listeners,
      computed, the three link tables, hook instances, keyed slots, owned scopes, tickers, post-layout,
      tasks, departures), and `tests/resource_census_probe.rs` mounts a body that spends a hook cell,
      a keyed slot, an effect, an interval and a post-layout callback, replaces the root with one that
      holds nothing, and asserts the *whole* census is back where it was — plus that an idle frame
      cannot move it (a census that counts something chaotic would pass the first probe and mean
      nothing) and that a signal the caller holds is not taken. Two of those kinds registered nothing
      under this construction — `use_effect` and `use_interval` both censused zero — so their release
      is still only witnessed by their own probes, not by the census; that is the one coverage hole to
      close first. What the item still owns is the shape: teardown remains hook cells, tickers,
      post-layout callbacks, task handles, portals and focus stops each with their own retirement path,
      and `drop_instance_subtree_state` reaching the ones it knows about.
  - Why it stays open: a resource that is only released because every path remembered it is a leak
    waiting for the next resource kind — and the census measures today's lucky answer, it does not
    make the next kind safe. `never-crash.md`'s policy and `audit-defensive.md`'s gates are the shape
    this wants: one owner, and a type that makes forgetting impossible.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs` (`drop_instance_subtree_state`),
    `runtime/{tickers,post_layout}.rs`, `reactive/task.rs`, `dsl/portal_registry.rs`,
    `crates/ui/riode-input/src/controller.rs`.
  - **The two kinds that censused zero are a lifecycle finding, not a hole in the probe** (measured
    2026-12-10). A body that calls `use_effect` and `use_interval`, built in a build window and then
    handed to a fresh `Engine`, censuses `effects: 0, tickers: 0` — before the first frame, after it,
    and after a rebuild driven by a signal the body reads (`hook_instances: 1` throughout, so the scope
    and its hook state are there). The same body built under `Cx::enter_keyed` and *never* handed to an
    engine censuses `effects: 1, tickers: 1`, and a write to its dependency re-runs the effect. So the
    registrations exist and the build window does not drop them (`end_build_window(true)` leaves both
    counts intact); what drops them is `mount` taking the tree: the engine opens its own build window,
    and the first commit sweeps every effect, listener and ticker tagged with the *previous* generation
    as a stale twin. Right for a rebuild — an aborted build's registrations must die — wrong for the
    adoption of a tree that is being mounted for the first time, where nothing superseded anything.
    That is the owner failing in the direction the item predicted: not a leak left behind, but resources
    released because no path owned them at the moment of adoption. Two candidate shapes: `switch_root`
    adopts the open window's generation instead of starting a new one, or a registration made outside
    any committed window belongs to its *scope* (`register_ticker_for`'s `push_scoped` already carries
    the field) and is retired with the scope rather than by generation.
  - Gate: met 2026-12-10 by `tests/resource_census_probe.rs` (see above), for every kind the adopted
    tree keeps; the two above are what the probe measures as zero until the adoption path stops
    sweeping them.
  - Source: `adversarial.md` A02 (the audit's evidence is `reactive/hooks.rs`, `runtime/`,
    `dsl/portal_registry.rs`; the item has not been re-verified here since that audit).

**A10 is fixed 2026-12-10 on the boundary a type can hold, and decided on the one it cannot.**

The thread boundary is now the type's: a `Copy` handle used to be `Send`, because the marker it
carried was `Cell<()>` — `Send` but not `Sync` — so moving one into a `thread::spawn` closure
compiled and failed later, at the read, where the ambient engine is simply not there. The marker is
now `*const ()`, which is neither, and `Copy` does not imply `Send`: the handle stays copyable into
every closure a view builds and cannot leave its thread. Two `compile_fail,E0277` doctests on
`Signal` pin it — one for a move, one for a shared reference — and the first one *compiled* before
this change, which is what makes it a fence rather than a comment. `cargo check --workspace
--all-targets` shows nothing in the tree moved a handle across a thread, so nothing had to be traded
away for it.

The engine boundary is decided, not fixed, and the decision is recorded under "Decisions that bind"
below.

## Decisions that bind

**A handle names its engine by epoch, and resolution panics.** A `Signal` is an id plus the epoch of
the runtime that minted it, and every read resolves through `reactive::ambient` — the driven region's
stack top, else the last runtime created or guarded on the thread — and panics naming *both* epochs
when they disagree (`ambient_tests.rs` pins every arm: foreign engine, dropped engine, nested regions,
no runtime at all).

It could be a type instead, and the before/after is short:

```rust
// today: Copy, engine checked at resolution
pub struct Signal<T: 'static> { id: SignalId, epoch: u64, _marker: PhantomData<(fn() -> T, *const ())> }

// spelled in the type: no Copy, a lifetime in every position that names a signal
pub struct Signal<'e, T: 'static> { id: SignalId, engine: &'e Runtime }
```

The second is not a local change. `Signal<T>` sits in props, hook returns, `view!` attribute
positions, handler captures and every `move ||` closure a component body produces; a lifetime there
means `'static` closures can no longer capture a handle by value, so each one clones an `Rc` handle
instead of copying a value — which is what the whole `Copy` design exists to avoid, and it is why the
DSL reads as it does. The runtime check is not a fallback for a missing type: it is a *loud,
deterministic* one, it names both engines and the remedy, and the value it protects is that a handle
means exactly one graph.

What would reopen it: a second `Copy` handle kind that can reach another engine without a resolution
(the `task` handles were the candidate and hold `Rc`s), or a build where a foreign-engine read becomes
reachable through a path that does not go through `resolve`.
