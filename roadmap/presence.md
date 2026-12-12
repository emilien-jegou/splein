# presence.md — the exit contract: what a removal waits for

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` open, waiting on an
> owner decision · there is no `[~]` — see `.agents/roadmap-process.md`

The owner's API, 2026-12-16. A component that wants a departure declares it in its own body, and the
removal is the only thing that has to know:

```rust
// async — the swap happens, the pixels linger. The leaving subtree stays mounted until its
// completion lands; the incoming branch is built and shown now.
let exit = use_exit(Transition::ease(0.24));
<Panel opacity={exit.progress().map(|p| 1.0 - p)} />

// block — the swap waits. The incoming branch is not mounted until the outgoing subtree has
// fully left the display.
let exit = use_exit_block(Duration::from_millis(240));
<Panel opacity={exit.progress().map(|p| 1.0 - p)} />
```

`ExitCompletion` is what "done" means: a `Transition` completes when the transition settles, a
`Duration` when the clock passes it. The point of the pair over `<if presence=…>` is that the
declaration lives at the node that animates, is inherited by nothing, and works at any depth —
inside a component body a branch cannot reach.

It applies to every removal, because there is only one removal path: an `if`/`else` swap, a `match`
arm, a keyed `for` row, and a reflowed child are all `ChildOp::Remove` in `reconcile_children`.

## The states

| State | The swap | The space the leaver held | Where |
| :--- | :--- | :--- | :--- |
| immediate | now | given up now | no hook, no `exit=` |
| async | now | given up now — the ghost paints outside flow | `use_exit(…)` |
| async, holding | now | held until it lands | `exit=` + today's `PresenceMode::Wait` |
| block | when the last completion lands | moot: nothing is arriving to compare against | `use_exit_block(…)` |

`async, holding` is today's default and it *doubles* the flow: `reconcile_children` chains
`kept_leavers` after the resolved children, so a branch swap keeps the old children in the parent's
order while the new ones mount. That is why `block` is wanted for a branch swap, and why the
in-flow ghost is the state whose spelling is undecided below rather than a third hook.

## What constrains it

- **The unit is the removal, never the branch.** One row leaving must not hold the list's reflow;
  the pending set is scoped to the removed subtree.
- **Defer the purge, never the build** — except `use_exit_block`, the one sanctioned exception. That
  exception has a price: the incoming branch's mounts, effects and fetches are delayed by the
  outgoing exit. Block is for a departure that must be *seen*, not for a cheaper cross-fade.
- **A leave is inherited.** A removal enters `SlotPhase::Leaving` on every node of the subtree that
  declares a departure, all at `t = 0`. Today only the reconciled-away child starts a run, from its
  own `style.exit`, so a nested `exit=` is dead unless every ancestor above it also declares one.
- **One clock, subtree settle.** A leaver is purged when nothing in its subtree is still `Leaving`
  or `Entering`. Today `run_presence_step` purges on the leaver's own settle and `purge_node` →
  `arena.remove_with` takes mid-flight descendants with it.
- **Flow is decided once, by the node that had a slot.** Only the removed child participates in its
  parent's order; a descendant never has one at stake.
- **Completion is engine-owned.** `Transition` and `Duration` are clocks the presence step already
  advances, so a blocked branch cannot hang on a promise. An arbitrary completion (a future, a
  callback, a "report when done" handle) is the trust protocol this framework keeps deleting: it
  needs a deadline, cancellation, and an owner when the registrant forgets. Exit work the engine
  cannot time — a save in flight — is pending *state*, published as an axis the caller reads.
- **Re-entry revives.** A key that comes back before the run lands must find its node alive and
  clear the phase; a live child is never purged by a stale run.
- **The hook is per-mount and inert until removal.** A component that calls `use_exit` and is never
  removed pays for a slot and nothing else.

## Scenarios and what each one decides

| Scenario | Verdict |
| :--- | :--- |
| child removed, no declaration, no hook | purge in the same reconcile — the fast path stays free |
| `use_exit(Transition)` | swap now; ghost advanced by `run_presence_step` until the spring settles |
| `use_exit(Duration)` | same clock, linear progress; `Duration::ZERO` must not enter the phase at all |
| `use_exit_block(…)` | the new branch is not built until the last completion in the old subtree lands |
| two siblings, different durations, async | each lands on its own clock; no wait between them |
| two siblings, block | the later one gates; the branch waits for the max |
| nested `use_exit` inside a leaving subtree | composes: the child's run starts on the ancestor's frame, the ancestor's settle waits for it |
| a nested branch that flips *during* a leave | its own run starts then; the ancestor must not purge it mid-flight |
| condition flips back mid-exit (re-entry) | revive: clear the phase, cancel the run, keep the node. Today the stale run purges a live subtree |
| keyed `for`, row removed | per row, like any child; the list never waits |
| keyed `for`, reorder | not a removal: `ChildOp::Reuse`, no run, no ghost |
| `match` arm swap / `if` branch swap | one path, so the same contract |
| removal inside an already-leaving subtree | starts at its own frame; the outermost leaver owns the purge |
| first mount / enter | not a removal: unchanged (`enter=`); `use_enter` is the symmetric question, p3 |
| ghost hit-testing and focus | out at the decision, not at the purge — a click must not land on a branch the app swapped away |
| accessibility tree | out at the decision, like interaction |
| damage and retained layers | a ghost keeps painting until purged, so damage must include it and the layer cache must not hand its key to the incoming content |
| layout motion (FLIP) | a ghost is not an arrangement participant |
| scroll windowing | a ghost inside a windowed list must not be dropped by the window's band |
| completion that never lands | async: a ghost that leaks (bounded by the scheduler's `DAMP_FRAMES` damping); block: a branch that never shows. Both need an incident, not a silent frame loop |
| hot reload | a stuck exit looks like a frozen app, which is the dev loop's worst failure mode |
| a component whose own transition is mid-flight when its ancestor is removed | its run continues to settle; presence owns the clock, not the component |

## p1

- [ ] 🧭 **[PENDING] The in-flow ghost has no spelling on a bare chain** — once the control-flow tags
  went (2026-12-16), `<if presence="pop">` went with them: the leaver-in-flow contract has no per-node
  spelling, and the candidate is still the leaver's own `layout-presence="absent" if @leaving` arm.
  - Why: it is the one thing a tag carried and a chain cannot, and `Pop` is otherwise reachable only
    from Rust through `presence_wrap`.
  - Needs: the owner's call on the spelling. The options are (a) the leaver's own
    `layout-presence="absent" if @leaving` arm — per-node, reactive, reuses a prop that already means
    "I take no slot"; (b) a second axis on the branch; (c) a mode word back on the chain, which would
    reintroduce the tag by the back door.
    ```rust
    // before — a mode word on the branch, applied to every child it built
    <if {open.get()} presence="wait"> <Row /> </if>

    // after — the leaver states its own participation
    if open.get() { <Row if @leaving { layout-presence="absent" } /> }
    ```

## p2

- [?] 👁️ **[?] The retained layer's key against a ghost** — the damage half of this item was
  reverified on 2026-12-16 and is **already satisfied**, so it is gone: a leaver is marked
  `PAINT | INTERACTION` every frame it advances (`presence_step::apply_run`), the purge files its
  `last_painted_bounds` into `removed_damage` (`tree/arena.rs`), and the damage pass drains that into
  the plan on the same frame (`runtime/frame.rs` → `pipeline/damage.rs`, `removed_rects`). What is
  left was the half nobody had read: the renderer's retained layer cache must not hand a ghost's key to
  the content arriving behind it. **Read on 2026-12-19, and it cannot:** the cache is keyed on the
  node's packed *generational* identity, not on an author key — `LayerId::from_packed`
  (`scene/command.rs`, fed at `pipeline/compile/hierarchy.rs`), with `cached_hit` also requiring
  `entry.revision == revision` (`renderer/layers/cache.rs`). A ghost and the content behind it are two
  different nodes with different generations, so the entry cannot be handed over. The reading half is
  therefore satisfied too; only the two-frame probe is unwritten.
  - Why: a reused key paints the old subtree where the new one should be, which is a wrong frame and
    not a stale one.
  - Where: the retained layer cache in the engine (not `riode-core`), so this needs the renderer's
    own suite rather than the headless one.
  - Gate: a two-frame probe over a ghost and a swap behind it, asserting the arriving content's key
    resolves to its own entry while the ghost is alive.

**Landed 2026-12-20 — the exit contract is visible in the devtools inspector.** A pending removal has
no on-screen witness: a departure that is slow and one that has hung look identical, and the trace log
was the only place to tell them apart. The hover label now carries a line for any box the engine is
still animating — `leaving 0.12s · clock · blocks the swap` — and a box at rest carries none, because a
readout every hover shows is a readout nobody reads.

The fact is stated once, in core, and both phases read it: `tree::PendingPresence` (`phase`,
`completion`, `remaining`, `blocks`) with `TreeArena::pending_presence(id)`, filled off the run the
engine already holds. `completion` is what the item called the completion kind and it is the two ways a
run is timed — `Axes` for an `exit=`/`enter=` declaration, `Clock` for a hook (`ExitRun::remaining` is
new and measures against the same length `advance` lands on, so the sentence cannot claim time an axes
run does not owe). `blocks` is the branch a reader is waiting on: a `use_exit_block` departure.

Where: `crates/core/riode-core/src/tree/presence_report.rs`, `TreeArena::pending_presence`;
`crates/riode/inspector/src/model.rs` (`InspectedBox::presence`), `report.rs`
(`report::presence`), `inspector.rs` (the line above the props). Gates: `presence_report_tests` — a box
at rest, a clock departure's remaining time halfway through it, a blocking departure, an axes
declaration, an arrival — and the inspector's own formatting test. The build also caught a real
feature-combination break on the way: `riode-primitives` re-exported `ViewportOptions` without the
`#[cfg(feature = "scroll")]` its `mod` carries, so any crate taking `riode-primitives` without `scroll`
(the inspector does) failed to compile. One line, fixed.

- [ ] 🧭 **[PENDING] Whether an arbitrary completion is ever accepted** — the hook
  takes `impl Into<ExitCompletion>`; `Transition` and `Duration` are engine clocks. A third kind —
  a signal or handle the app completes (a save in flight, a video fade) — would let a departure
  wait on work the engine cannot time, and would make a blocked branch hang on a registrant that
  never reports. The alternative is what the axes work already provides: the component publishes
  `#[axe] saving: bool`, and the caller holds the slot with `if @saving { layout-presence="present" }`.
  - Costs: accepting it buys expressiveness for asynchronous exits and costs a deadline, a
    cancellation path and a "registrant vanished" failure mode; refusing it keeps the exit contract
    hang-free and leaves asynchronous departures to a surface that is already declarative.

- [ ] 🧭 **[PENDING] One door: `exit=` and `use_exit` over one clock** — `exit="opacity 0 y -8"` and `use_exit(Transition::…)` are two spellings of one clock; the
  element form is the only one that can be written on a leaf, and the hook is the only one that can
  be written inside a component.
  - Costs: keeping both is honest if they are stated as one thing read at two positions (`exit=` is
    the trajectory, the hook is the completion); deleting `exit=` would remove the only spelling a
    leaf has, and the presence machinery reads its trajectory from that declaration.

## p3

**Landed 2026-12-20 — `use_enter`, the mirror of `use_exit`.** `enter=` is an element declaration: it
names axes on a tag. A component that wants to *paint* its arrival — read a clock rather than name a
trajectory — had no node to write it on, which is exactly the asymmetry the item named.

The two hooks are now one mechanism from two sides: `use_enter(completion) -> Enter { progress, done }`
files an `Arrival` in a hook slot and registers it on the runtime against the building scope
(`runtime.component_arrivals`), and the *mount* — which has a node and no scope — finds it through
`owner_scope`, exactly as a removal finds a `Departure`. `ExitRun::clock_entered` is the run (no axes,
a settle, the handle), `presence_step` publishes the clock beside the departure's, and
`clear_arrival` is called from the same two places `clear_departure` is: a live component keeps
painting from those signals, so the purge — not the mount that started the run — is when they stop
being anyone's.

The two are **alternatives, not a sum**: an element that states `enter=` wins and the hook's clock stays
at zero, which is what the third test pins. There is no `use_enter_block` because an arrival holds
nothing back.

Where: `dsl/presence.rs` (`Arrival`, `Enter`, `use_enter`, and `building_scope` shared with
`departure`), `dsl/presence_exit.rs` (`arrival`, `clock_entered`), `dsl/reconcile_children.rs`
(`start_arrival`), `runtime/presence_step.rs`, `reactive/runtime.rs` (`release_clock` now takes the
signal pair, since both hooks own one). Gate: `dsl/enter_hook_tests.rs` — the clock starts at mount and
is mid-flight one frame in, it lands on the length the component asked for (not the engine's default
0.2 s), and an `enter=` declaration is not also given a clock.

