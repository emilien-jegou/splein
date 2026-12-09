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

- [ ] 🧭 **`use_exit` / `use_exit_block` with `ExitCompletion` over `Transition` and `Duration`** —
  the owner's API. One hook per removal, returning a handle with `progress()` and `done()`; the
  block form defers the incoming branch's mount, the async form defers only the purge.
  - Why: a component cannot declare its own departure today; `exit=` is written by whoever holds the
    element, so a self-animating card is unsayable from inside its body.
  - Where: `dsl/presence.rs` (the handle and `ExitCompletion`), `dsl/hooks.rs`, `dsl/element.rs`
    (`presence_mode` becomes the completion), `runtime/presence_step.rs`.
  - Gate: `presence_exit_probe.rs` — async: the incoming child exists in the arena on the removal
    frame while the outgoing one is still painted; block: it does not exist until the completion
    lands. `Duration::ZERO` mounts it on the same frame as the removal.
  - What the hook *is* (settled 2026-12-16, and it changes the shape): a clock, not a target list.
    `use_exit(Transition::ease(0.24))` names how long the departure lasts; the component paints
    itself from `exit.progress()`, so the hook never carries exit axes — `exit=` keeps those. That is
    why the two take different things: `Transition`/`Duration` are *completions*, `"opacity 0 y -20"`
    is a *trajectory*. `use_leaving()` already publishes the flip (`Ctx<bool>`, `presence.rs:127`),
    so half the machinery is there; what is missing is the length and who waits for it.
  - How the hook reaches the removal (mapped twice, 2026-12-16): the first door is wrong. The
    runtime's node-to-hooks map is keyed only — `element_hook_instance(&Key)` /
    `link_element_hook_instance` (`reactive/runtime.rs:708`) — which covers a keyed component and not
    `<Panel />` inside an `if`, the case the hook exists for. The second door is the right one: every
    component node already carries `ComponentOwner` (`tree/node.rs:25`, set by
    `NamedComponentBoundary::reconcile`, `dsl/component.rs:136`), whose `instance` is the component
    identity. Give that record the building scope (`HookScope` from `hooks::current_scope()`) and the
    Remove arm can ask the scope for a completion. The open question is *when* it is knowable: the
    boundary reconciles the element its body returned, which is after the body ran, so the scope has
    to be captured where the body is entered, not where its result is reconciled.
  - What a completion does to the run: `ExitRun` today is a list of axes and `advance` is `all axes
    landed` — an empty list is *immediately* done (`presence_exit.rs:158`). So a hook run has to
    carry a settle of its own (a duration, or a spring's arrival), which is the one change the hook
    asks of the engine. `use_exit_block` adds the other half: the incoming branch's mount waits, so
    the purge and the swap are two different deferrals of the same clock.
  - Needs: the inheritance above (landed) and the naming decision below.

## p2

- [ ] 🧭 **The in-flow ghost: one spelling for "hold my slot while I leave"** — `PresenceMode::Wait`
  keeps the leaver in the parent's order, which doubles the flow with the incoming branch; the
  owner's API makes both hooks give the slot up, so today's default has no home. Candidate: the
  leaver's own `layout-presence="absent" if @leaving` arm, which is per-node, reactive and reuses a
  prop that already means "I take no slot".
  - Why: without a home for it, "the new list row slides in while the old one collapses" is
    unsayable, and the double-flow frame is the bug the block form exists to avoid.
  - Where: `dsl/presence.rs`, `dsl/axis.rs` (`LEAVING` beside `HOVERED`), `input/router.rs`
    (`write_axis_bit`).
  - Gate: a probe where the incoming row's box lands where the outgoing one stood, in one frame.
  - Needs: the owner's call on the spelling (see `[PENDING]` below).
    ```rust
    // before — a mode word on the branch, applied to every child it built
    <if {open.get()} presence="wait"> <Row /> </if>

    // after — the leaver states its own participation
    if open.get() { <Row if @leaving { layout-presence="absent" } /> }
    ```

- [ ] 🧭 **A ghost is damaged, drawn and never re-keyed** — a leaving subtree keeps painting, so
  its region belongs in the frame's damage until the purge, and the retained layer cache must not
  reuse its key for the content arriving behind it.
  - Why: a retint or a scrolled ghost that stops being damaged leaves a stale frame; a reused key
    paints the old subtree where the new one should be.
  - Where: `runtime/presence_step.rs` (the damage union), `renderer/layers/retained.rs` (the key).
  - Gate: a damage probe over two frames with a ghost and a swap behind it.

- [ ] 🧭 **The exit contract is visible in the devtools inspector** — a pending removal, its
  completion kind and the time it has left, per subtree; block mode says which branch is waiting.
  - Why: a block that is slow is indistinguishable from a hang, and the inspector is where a
    frame's reasons are already read.
  - Where: `riode-devtools`, the presence step's tally.
  - Gate: a `devtools` test reading the pending list for a scripted exit.

- [ ] 🧭 **[PENDING] The in-flow ghost's spelling** — options: (a) the leaver's
  `layout-presence="absent" if @leaving` arm and a sixth engine axis, per-node and reactive;
  (b) a word in the block/async handle (`use_exit(…).holding()`); (c) keep `presence=` as a prop on
  the leaver. (a) is the one that composes and duplicates nothing; (b) moves the decision into the
  hook that no longer knows about layout; (c) re-states `layout-presence`.
  - Costs: (a) adds `LEAVING` to the engine vocabulary and makes an axis readable only on the node
    that owns it — which must be written down; (b) needs no engine change and reads as a modifier,
    at the cost of a second axis of configuration in one call; (c) is the smallest edit and keeps a
    word whose only job is to contradict `layout-presence`.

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

- [ ] 🧭 **`use_enter` for symmetry** — `enter=` is an element declaration today; a component that
    wants to animate its own arrival has the same problem `use_exit` solves in the other direction.
  - Why: an asymmetric pair is a papercut that becomes a second design later.
  - Where: `dsl/presence.rs`.
  - Gate: a probe asserting an enter run starts from the component's own declaration.
