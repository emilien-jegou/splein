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

**A02's adoption hole is fixed 2026-12-10; what the item still owns is the shape.** The census
measured `use_effect` and `use_interval` at zero for a tree built in one build window and then handed
to a fresh `Engine`, and the cause was the commit, not the probe: `mount` opened a window of its own,
found no build for those instances, and swept every effect and ticker tagged with the *previous*
generation as a stale twin — so a mounted subtree rendered and every effect it installed was dead on
arrival. The commit now asks which older-generation instances are still owned by a live registration
(`hook_states` or `keyed_hook_states`) and did not rebuild in this window, and keeps their tickers
(`ReactiveRuntime::instances_adopted_by`, `TickerRegistry::sweep_build`); superseded and dead owners
are still swept, and the panic path is untouched — a window that unwinds still drops exactly what it
registered. `tests/resource_census_probe.rs` now asserts the body's effect and ticker survive the
mount, and zeroing the adoption set makes both assertions fail (`effects: 0, tickers: 0`), which is
the finding as it was written. Adoption was the right shape of the two candidates: it keeps a
registration owned by generation *and* scope rather than replacing one with the other.

What is left is not a hole in the census but the number of retirement paths behind it.

**A02 is closed 2026-12-12, and the part it asked for is dropped as the wrong shape.**

The finding was sound: a resource released only because every path remembered it is a leak waiting for
the next resource kind, and teardown was six retirement paths (hook cells, tickers, post-layout
callbacks, task handles, portals, focus stops). The proposed answer was *one owning type*, and that is
the part being dropped — not deferred, dropped. It would be a sixth mechanism beside the six, its
guarantee would still be "every registration site remembered to file under it", and the thing it buys
(a single `Drop`) cannot cover state that outlives the node by design (a task already on a worker, a
portal's handle).

What has that guarantee instead is the census, and it is stronger than a type: `ReactiveRuntime::census`
is **one exhaustive struct** over every registry the runtime retains, so a seventh resource kind cannot
be added without adding a field to it — the compiler asks. `tests/resource_census_probe.rs` then mounts a
body that spends every kind, replaces the root, and asserts the whole census returns to where it was,
that an idle frame cannot move it, and that a caller-held signal is not taken. That is enforcement, not
convention: the next kind fails to compile until it is censused, and fails the probe until it is
released. The adoption bug the probe found (`use_effect`/`use_interval` measured at zero, because the
first `mount` swept the body it was handed) was fixed under this item on 2026-12-10, which is what the
census was for.

The residual, recorded rather than hidden: `drop_instance_subtree_state` reaches the kinds it knows
about, so a kind added *without* a census field plus a probe line would be released late. That is a
weaker failure than the original (it is late, not never) and it is the price of not building a seventh
mechanism.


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
