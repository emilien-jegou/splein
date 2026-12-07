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

- [ ] 🧭 **The element form of `animate`.** Landed `animate` is value-only — `animate(from: f32,
  to: f32, write)` in `crates/core/riode-core/src/anim/timeline_seq.rs`. The `(ref, prop, target)`
  spelling needs a per-element setter path through the props machinery, so it cannot ride existing
  plumbing.
  - Why: one-off imperative animation of a prop is the most common Motion call; today every site
    writes a closure plus a signal, or reaches for `Transition::bind` and owns the follower forever.
  - Where: `anim/timeline_seq.rs` (`animate`, `animate_with`), `anim/timeline.rs`, and the
    per-element setter path in the macro crate.
  - Gate: `animate(ref, x, 100.0)` and the `Transition::spring(...)` form compile; a seeked handle
    lands the prop at the right value with no frame budget.

  ```rust
  // before — value-only: the prop is named twice, once to read `from` and once to write
  animate(x.get(), 100.0, move |v| x.set(v));

  // after — the element is the subject and the prop is named once
  animate(&target, x, 100.0);
  animate_with(&target, x, 100.0, Transition::spring(Spring::bouncy()));
  ```

- [ ] 🧭 **An imperative control surface (`use_animation_controls`).** None exists: `use_playback`
  returns `(Signal<f32>, ControllerHandle)` for one transition, and nothing addresses "whatever is
  animating on this element".
  - Why: a host answering a gesture mid-flight (cancel a reveal, jump to the end) has no handle to
    name.
  - Where: `reactive/hooks.rs` (`use_playback` is the nearest shape), `anim/timeline.rs`.
  - Gate: `start(...)` returns something awaiting `.finished()`; `stop()` leaves the value where it
    is rather than at the target.

  ```rust
  // before — a handle for one transition: pause and seek, no stop, and nothing
  // addresses "whatever is animating on this element"
  let (_v, ctl) = use_playback(Transition::ease(0.4, Ease::OutCubic), 0.0, 1.0);
  ctl.pause();

  // after — one handle naming every animation on the element
  let anim = use_animation_controls(&target);
  anim.stop();                     // leaves the value where it is, not at the target
  anim.start(reveal).finished();
  ```

- [ ] 🧭 **A target-first timeline segment.** `TimelineBuilder::then(from, to, transition, write)`
  buries four meanings in positional arguments: the write closure is noise and `from` is usually
  "the current value", which nothing can read as such.
  - Why: once `from` defaults at play time, retargeting rules apply for free; today every segment
    reads its own value out only to pass it back in.
  - Where: `crates/core/riode-core/src/anim/timeline_seq.rs`.
  - Gate: a two-segment timeline in the new spelling produces the same playhead schedule as the
    `then` form, asserted by seeking both.
  - Needs: a decision — replace `then`, or keep both against the one-primitive-per-concept rule.

  ```rust
  // before — four positional meanings, and `from` read out only to be passed back in
  timeline().then(x.get(), 100.0, spring, move |v| x.set(v)).play();

  // after — target-first; `from` defaults to the current value at play time
  timeline().to(&x, 100.0, spring).play();
  ```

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

- [ ] 🧭 **Spring `bounce`/`duration` sugar.** `Spring` offers `new`, `snappy`, `bouncy`, `smooth`,
  `with_velocity` and `parse`; Motion's `{ bounce, duration }` pair (author the feel, get
  stiffness/damping) has no equivalent.
  - Why: designers author feel in bounce and duration; asking for stiffness and damping is why every
    shell hard-codes the same four numbers.
  - Where: `anim/spring.rs`, `anim/transition.rs` (the `spring:preset` grammar takes the pair).
  - Gate: a bounce/duration pair solves to a damping ratio and settle time within tolerance of the
    simulated run; round-trips through the string form.

  ```rust
  // before — the feel is two physics numbers, guessed and then copied into every shell
  Transition::spring(Spring::new(250.0, 14.0, 1.0)).bind(target);

  // after — author the feel; the pair solves to stiffness and damping
  Transition::spring(Spring::bounce(0.4, 0.6)).bind(target);
  Transition::from_str("spring:bounce=0.4:duration=0.6");   // the same, as a grammar
  ```

- [ ] 🧭 **A finite repeat with a delay.** `Repeat` (`anim/transition.rs`) is `Once`/`PingPong`/`Loop`
  and `TimelineHandle::repeat(times)` a count; neither carries a repeat *delay*, and they do not
  combine.
  - Why: a pulsing indicator needs "5 times, 200 ms apart", which today is a hand-rolled effect.
  - Where: `anim/transition.rs`, `anim/timeline.rs`.
  - Gate: a 3× repeat with a 200 ms delay finishes at the expected total time on a test clock.

  ```rust
  // before — a count with no gap: the 200 ms between pulses is a hand-rolled effect
  timeline().then(0.0, 1.0, pulse, move |v| o.set(v)).play().repeat(3);

  // after — count and gap in one declaration
  timeline().then(0.0, 1.0, pulse, move |v| o.set(v)).play().repeat(3).delay(0.2);
  ```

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

- [ ] 🧭 **A steady-state `animate=` prop.** The group schema
  (`crates/core/riode-elements/macros/src/schema/group.rs`) declares `enter`, `exit`, `transition`
  and `layout_id` and nothing for the middle phase, so `<g animate="opacity 1 y 0">` does not parse
  while `enter=`/`exit=` do.
  - Why: enter/steady/exit is one grammar in three phases; without the middle one a re-target is
    spelled `.animated(t)` per prop.
  - Where: `macros/src/schema/group.rs`, `riode-core/src/dsl/group_def.rs`, `dsl/presence.rs`
    (`ExitDeclaration::parse` is the shape to reuse).
  - Gate: all three phase strings share one parser test table; `animate=` re-targets on change.

  ```rust
  // before — the middle phase is a follower per prop, wired by hand
  let x = spring.bind(target_x);
  <g x={x.get()} opacity={opacity.get()} />

  // after — enter/steady/exit are one grammar in three phases
  <g animate="opacity 1 x 0" exit="opacity 0 ease 0.15" />
  ```

- [ ] 🧭 **Variant propagation to children, and orchestration inside a variant.** `VariantMachine`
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

- [ ] 🧭 **A `Sync` presence mode.** `PresenceMode` (`riode-core/src/dsl/presence.rs`) has `Wait` and
  `Pop`, and `<if presence=…>` maps only those two (`macros/src/engine/if_node.rs`). Motion's third
  mode — leaver and entrant animate concurrently — has no spelling.
  - Why: a tab switch that fades through rather than out-then-in needs it, and the exit machinery
    already supports an overlap; only the policy is missing.
  - Where: `dsl/presence.rs`, `dsl/reconcile_children.rs`, `macros/src/engine/if_node.rs`.
  - Gate: a replacement mounts while the leaver's exit runs and both are in the scene for the
    overlap window, with the other two modes' timings unchanged.

  ```rust
  // before — two modes only: out-then-in, or in at once; never both in flight
  <if open.get() presence="wait">
      <g exit="opacity 0 y -8">"tab"</g>

  // after — the third mode: the entrant mounts while the leaver is still leaving
  <if open.get() presence="sync">
      <g exit="opacity 0 y -8">"tab"</g>
  ```

## Test-mode policy

- [ ] 🐛 **Retire or justify the global `skip_animations` flag.** `anim/config.rs` exposes
  `skip_animations()` / `set_skip_animations(bool)` as process-global state — exactly the design the
  API rejected, because a test-mode toggle on engine-global state races between parallel test
  runtimes (the runtime under test is created while the flag is set, and so is every other test's).
  `instant(body)` is the scoped form and is the one to keep.
  - Why: one test that forgets to reset it silently disables animation for the rest of the binary.
  - Where: `anim/config.rs`.
  - Gate: `cargo test -p riode-core` with the flag set and never reset leaves the other animation
    tests passing — or the global goes away and `instant` + `Transition::instant()` cover the case.

## Deferred, with reasons

- [!] 🧭 **`use_cycle` and `use_unmount(callback)`.** A cycle is a `Signal<usize>` plus a map; add it
  only if views keep hand-rolling it. Teardown is drop-based — an `Effect` disposes when dropped,
  which is why `scrub` returns one to hold — so an effect in a slot is the idiom, not a callback.
## Decisions that bind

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