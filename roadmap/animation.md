# animation.md — the motion API: what is left of tweening, easing, springs, the declared phases and presence

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Sources: `animation-desired.md`, `motion.md`. **Both are stale** — they mark as future much that has
landed, so this file lists only what the code lacks. Verified landed, not repeated:
`Signal::watch`, `FmtRead`, `x.velocity()`, `use_frame_clock()`, `use_effect_post_layout(|dt|)`,
`#[props]` bundles with `{..p}` spread, `Transition::bind`/`x.tracked(t)`/`Transition::animate`,
`animate(from, to, write)`, the `timeline()` builder and `Position` grammar with labels, the
`TimelineHandle`, `scrub`/`Scrub::Smooth`, gated `transition=`, `enter=`/`exit=`, `<if presence>`,
`use_variants`, `use_observer`, `MotionConfig`, `DevScrubber`, `split=`, `filter=`, `<vec>` morph.
The layout, gesture, scroll-driven and stagger landings (`use_flip`/`use_layout`/`use_layout_id`,
`ElementRef::viewport_progress`, `ScrollInfo`, `ReorderState`, `from=` + `timeline=`) all landed and
closed their own file on 2026-12-08; what starts an animation without a `set` is therefore code, not
plan. The engine half is `animation-engine.md`;
scroll *publication* is `roadmap/scroll.md`; prop/grammar work `roadmap/dsl.md`; parked DSL surface
`roadmap/dsl-deferred.md`; reduced motion `roadmap/dsl.md` + `roadmap/audit.md` (M15). Paths below
are relative to `crates/core/riode-core/src/` unless they start with `crates/`, and `macros/` means
`crates/core/riode-elements/macros/` (there is no root `macros/`).

## The imperative layer

- [!] 🧭 **The element form of `animate` — `animate(&target, x, 100.0)`.** Landed `animate` is
  value-only: `animate(from, to, write)`, where the write is the signal the value already is.
  - What it would need: a **prop writeback**. A `GroupDef` carries closures *read* by the engine
    (`bindings.update_transform`, `update_paint`, …) and nothing that writes a prop into a mounted
    node; `ElementRef` exposes `rect`, `position`, events and `emit` — no setter. So
    `animate(&target, x, 100.0)` is a new binding direction, not a new spelling of an existing one.
  - Why it waits: the value is already a `Signal`, and the signal is already writable — `x.set(v)`
    *is* the writeback, which is why `animate(x.get(), 100.0, move |v| x.set(v))` compiles today
    with no new machinery, and why `Transition::bind` exists for the continuous case. A prop
    writeback whose only consumer is this one verb is the seam whose second implementation is not
    in sight, and it would put a second way to write a prop beside the signal that already holds it.
  - Re-open when something else needs to write a prop from outside the graph — a devtools editor, a
    gesture that owns a prop without a signal, a theme that retargets a mounted node.

- [!] 🧭 **An element-scoped control surface (`use_animation_controls`).** Two of the three verbs
  already exist per handle and only look missing: "cancel a reveal, jump to the end" is
  `Animated::jump_to` (writes the target *and* lands the track) or `ControllerHandle::seek(1.0)`, and
  "stop where it is" is `ControllerHandle::pause()`, which holds the value it is on.
  - What is genuinely missing is the **aggregate**: "whatever is animating on *this element*". No
    node-side animation registry exists — a `TransitionCell` is owned by a hook slot, not by a node —
    so naming the set means every follower registering with its node and unregistering on drop.
  - Why it waits: a registry is a leak surface (an unregister missed once pins a cell for the life of
    the node) and its first consumer would be this one verb. The three per-handle verbs cover the
    gestures the item names.
  - Re-open when a screen needs to cancel animations it did not create — a route teardown that must
    stop every follower under a subtree, or a devtools panel that lists what is in flight.

## Easing, springs and repeat

- [!] 🧭 **A multi-point easing curve (an arbitrary stop list).** `Ease` now has `Steps(n)`,
  `InBack`/`OutBack`/`InOutBack` and `Curve(Curve)`; what it still has no shape for is a curve
  described by more than one cubic-bezier's worth of points.
  - Why it waits: `Ease` is `Copy` because `Tween` and `Transition` are values — an authored
    transition is copied into a prop, a cell and a variant. A `Vec<Curve>` stop list would make
    `Ease` a heap value and change the semantics of every one of those copies; the shape that fits
    is a fixed-cap `[(Finite, Finite); N]`, which is worth building only once an author asks for a
    curve that one cubic-bezier cannot say. Nothing in the DSL asks for it today.
  - Where if it is ever wanted: `anim/ease.rs` (`Ease::Points`), `riode-grammar`'s curve parser.

## The declarative layer

- [!] 🧭 **`transition=` reaches exactly the props that have an intermediate value.** The declared
  transition serves the gated `x_when`/`y_when` followers and the default timing of `enter=`/`exit=`;
  `w`, `h`, `gap` and `transform_when` snap. This was written as a plumbing gap ("width follows need
  a non-scalar track"). It is not: three of the four have no intermediate value at all.
  - `Size` (`foundation/sizing.rs`) is an *intent* — `Fixed`, `Percent`, `Vw`, `Vmin`, `Fit`, `Fill`,
    `Fold`. `Fixed(100)` → `Percent(0.5)` has no midpoint, so a `w_when` follower would have to
    branch on the variant per frame and snap for every cross-intent case — the gated `if` in the
    value tree that this roadmap exists to avoid. `gap` is re-measured by layout, not painted, so it
    is not the follower's surface either.
  - `Transform` (`foundation/transform.rs`) is a **matrix** (a, b, c, d, tx, ty). Interpolating its
    entries is not interpolating a transform: half of a 90° rotation is the zero matrix, and
    `scale(0)` in the middle of a fade. The interpolable form is the op list (`TransformOp` in
    `riode-grammar/src/geometry.rs`), which is what the *author* wrote and what the paint flattens
    before it reaches this type — a follower would have to own the ops ahead of the flatten.
  - So the honest scope is: x and y are the whole domain of a scalar follower, and the item closes
    by recording that rather than by generalising the track. `documentation/.../10Transitions.mdx`
    already says exactly this ("what it animates is narrow, and worth knowing"), so the two agree.
  - Re-open only for the transform case, and only by moving the ops ahead of the flatten — a paint
    ABI change, which belongs with `pipeline/`'s material work and not here.

- [!] 🧭 **A steady-state `animate=` prop — blocked on the follower, not on a parser.** The phase
  grammar has two of its three phases wired (`enter=`, `exit=`); `<g animate="opacity 1 x 0">` does
  not parse. Note what this item now is *not*: the parser is trivial (`phases::parse` already accepts
  the axes and `enter=`/`exit=` share it), and the work was never there.
  - The obstacle is that every axis `animate=` could drive already **has a prop**: `opacity`, `x`,
    `y`, and `scale` (through `transform=`). So the attribute would set the same four values in a
    second vocabulary, with a different type (a string rather than a prop), a different resolution
    order, and a different animation policy — `opacity={0.5}` snapping while `animate="opacity 0.5"`
    glides is exactly the drift the one-primitive-per-concept decision forbids.
  - What the axis actually needs is the follower: a changing `opacity={…}` (and `x={…}`/`y={…}`)
    routed through the element's `transition=` when declared. Those three are scalars, so the
    follower can carry them — this is the same gap the `transition=` item records from the
    declaration side, and it is the one place to close it.
  - Re-open as an attribute only if a phase form turns out to do something the props cannot: a
    *sequence* (`animate="opacity 1 then y 0"`), or a pose whose axes cannot be spelled as props.
    Until then, `animate=` would be a second spelling of four props.

- [!] 🧭 **Variant propagation to children, and orchestration inside a variant** — deferred
  *(2026-12-15)*: **nothing in the tree uses `use_variants`.** The hook has no caller outside
  `riode-core`, so building parent-name propagation, `stagger_children` and a `variants=` attribute on
  top of it would be two layers of speculative surface: a spelling decided without the screen that
  needs it, and a mechanism with nothing to exercise it. The reason to build it is a real list that
  reveals item-by-item; until such a screen exists, the per-hook form is the honest answer and this
  item is a note about what the hook does not do. `VariantMachine`
  (`anim/variant.rs`) maps names to timelines and holds nothing else: a child does not resolve its
  parent's active name against its own variants, and there is no `staggerChildren`/`delayChildren`
  equivalent. There is also no `variants=` attribute — only the `use_variants` hook.
  - Why: a list revealing item-by-item is one named state on the parent, not N timelines wired by
    hand at every call site.
  - Where: `anim/variant.rs`, `dsl/variant.rs`, `anim/stagger.rs`, `macros/src/schema/group.rs`.
  - Gate: a parent `shown` state drives two children with their own variant maps at 0.05 s offsets;
    a child with its own map overrides per prop.

  ```rust
  // before — every child is a hook call, and the 0.05 s offsets are wired by hand
  let heading = use_variants(state.clone(), [("shown", || reveal_in())]);
  let row = use_variants(state.clone(), [("shown", || reveal_later())]);

  // after — one name on the parent, orchestrated once
  <g variants={card_variants} stagger_children=0.05>
  ```

## Presence

- [!] 🧭 **Presence: the entrant that waits for the leaver** — deferred *(2026-12-15)*: no screen
  needs it yet, and the two honest designs below each cost a real thing (tree surgery with an
  insertion op, or a re-derivation with different semantics). Named rather than rediscovered, taken
  when an app asks. `PresenceMode` has `Wait` and `Pop`, and
  both are about **flow**: `Wait` keeps the leaver in the parent's child order until its exit lands,
  `Pop` takes it out at once so siblings reflow while it ghosts. Neither is about *concurrency*, and
  this item was written as if one were — "a tab switch that fades through rather than out-then-in"
  already works: `Create` and `Remove` land in the same diff, so the entrant mounts while the leaver
  is still running under **both** modes. What has no spelling is Motion's `wait` in the other sense:
  **the entrant is held until the leaver's exit lands.**
  - Why it is not a one-line mode: the entrant is a `Create` op in the same reconcile as the `Remove`,
    and `resolved` must cover every new child index before `arena.set_children` may run. Three
    designs, and the cost of each is the reason this waits:
    - *Defer the whole reconcile* while the parent has a running leaver. Simplest, and wrong: live
      siblings freeze — their prop updates, text and height — for the whole exit, which a tab bar
      would show.
    - *Buffer the entrant's element* on the parent and splice it in at its index on settle. No freeze,
      but it needs an `insert_child(parent, index, id)` arena op, a pending list, and a key baseline
      that survives an insertion; one wrong index is a corrupted paint order, not a slow frame.
    - *Re-run the parent's children builder* when the last leaver settles, the way the scheduler
      already rebuilds dynamic segments. No tree surgery, but the spec is re-derived from *then*-
      current state rather than the state that asked for the mount.
  - Nothing in the tree consumes it today, and the two honest designs cost tree surgery or a
    re-derivation with different semantics. Take it when a real screen needs it, with the two
    candidates above named rather than rediscovered.
  - Where: `dsl/presence.rs` (`PresenceMode`), `dsl/reconcile_children.rs` (the `Remove` arm),
    `runtime/scheduler.rs` (the `pending_children` rebuild), `macros/src/engine/if_node.rs` (the word).

## Deferred, with reasons

- [!] 🧭 **`use_cycle` and `use_unmount(callback)`.** A cycle is a `Signal<usize>` plus a map; add it
  only if views keep hand-rolling it. Teardown is drop-based — an `Effect` disposes when dropped,
  which is why `scrub` returns one to hold — so an effect in a slot is the idiom, not a callback.
## Decisions that bind

- **Test mode is thread-scoped, and `instant` is its body-scoped twin.** `skip_animations` was a
  process-global atomic, which a parallel test binary breaks by construction: one test's setup
  silenced another test's animation. The flag is now thread-local — the reader is the thread that
  mounts — and `instant(body)` remains the form for a scope rather than a thread.
- **`timeline().to(target, landing, transition)` keeps `then` beside it.** They are one concept and
  two spellings because a segment that only needs a target should not restate its own reader and
  writer: `to` takes the value as the subject and reads `from` at play time, while `then` stays the
  general form for a computed start, a per-item landing and a write that is not a target's own.
- **A Riode signal is the motion value.** No `MotionValue` type. `.watch` is *signal-scoped and
  untracked* and stays distinct from `use_effect` (body-scoped, tracked) and `spawn_task` (async).
- **One primitive per concept, sugar short because it is the common case.** `t.bind(x)` /
  `x.tracked(t)` is the target-driven primitive, `Transition::animate(initial)` the
  self-contained spelling, `Spring::snappy().animate(initial)` the spring-driven sugar.
- `animate()` is a one-step timeline and there is one handle type — `AnimationHandle` never existed.
- **Retarget, never restart.** The same call again takes over from the current value, which is what
  makes a deactivated gate animate home with nothing written. A *tween* replays from its start on
  retarget, a *spring* continues — picking the wrong one is the most common bug in this engine.
- **The gate is the gesture style.** There is no `while_*` family: `if @hovered { … }` plus one
  element-level `transition=` is the mechanism, "last active condition wins" is its precedence, and
  the return trip is the retargeting rule.
- Stagger has one home — the timeline builder; the element form and the variant form lower into it.
- Viewport progress is the one primitive behind `in_view`, scrub and any `while_in_view`;
  `Scrub::smooth` is `Transition::animate` over the progress signal, not a `Scrub` struct.
- Presence's removal contract: the leaver is out of interaction the moment removal is decided and in
  layout until its exit ends. `use_leaving`/`use_presence_data` are context markers, not node-bound
  signals — the idiom is marker → map → bind.
- A modal is a route, not a second animation stack; layout transitions belong to presence, not the
  router.

## Priority 1 — the adversarial review

**A21 is fixed 2026-12-10, by making the default the declared one.** Layout motion used to be a
process-global switch (`anim::config::set_layout_motion`) with a per-box opt-*out*: once it was on,
every box glided and the only statement an author could make was `layout-motion="none"`. That is two
wrong things — a policy in the mechanism, and a default nobody chose. Now `Style::layout_motion` is
false unless declared, a container's `layout-motion="animate"` is inherited by its whole subtree
(leaves included), and `"none"` breaks one box out. The inheritance travels in a scope opened around
the container's child reconcile (`tree::style::{enter,inherited}_layout_motion`) because
`reconcile_children` re-parents a child list after reconciling it, so the tree cannot answer
"which container am I in" at the moment a style is written. `set_layout_motion` is gone.
`dsl/layout_motion_policy_tests.rs` pins the policy (inheritance two levels deep, the opt-out, the
undeclared tree still jumping, one container's declaration not reaching a sibling);
`10Transitions.mdx` teaches the declaration instead of the switch. Nothing in `examples/` used the
switch, so no demo changed behaviour — the builtin was already off everywhere.

