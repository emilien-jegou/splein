# hooks.md — a hook that takes a value is a method on that value

> **The feature.** One verb for "this value lives with this node": `<subject>.<method>(…)`. `.bind(x)`
> recalls a slot in the component, `.drive(x)` does not, and `on` is reserved for events. The whole
> surface, every hook in one listing, is `dsl-change.md` §6; this file is what is left to build. The
> **page** work is not here — it is queued in `roadmap/documentation.md`, under *Queued from features*,
> because a site page is written once for every feature that touched it.
>
> **Landed 2026-12-07:** `ElementRef::viewport_progress` / `in_view` / `flip` / `follow` (the ref is
> the query object, so the question is a method on it), `VelocityExt::velocity` on any readable
> `f32`, `ScrollInfoExt::scroll_info` on an offset, `VariantsExt::variants` on a state, and the free
> functions behind them are private helpers named `*_hook` — a hook that takes a value is a method
> on that value, and there is no longer a public function that says its subject twice.
>
> Earlier: `Transition::drive` (the non-recalling form, was `on`),
> `Transition::bind` (the hook, was `use_transition`), `Transition::animate` / `Spring::animate`
> (was `use_animated` / `use_spring`), the `.drive(transition)` sugar on any readable, and the
> `hook-subject` lint rule that names the method form at every remaining site. `Spring` answers all
> three verbs through one `transition()` conversion, so "a spring is a transition" is stated once.
> What is left below is the second half of the same sweep.
>
> **The rule, and where it came from.** Owner's call 2026-12-07: a constructor takes the minimum
> argument, and a hook whose first argument is the thing it is about becomes a method on that thing.
> Three findings turn that from a preference into a decision:
>
> 1. `.use(x)` cannot be spelled — `use` is a Rust keyword, so the method would need `r#use(x)`. The
>    verb is `bind`, which already means "tie a value to a live thing" in three subsystems:
>    `bind_ref=` (a node to a ref), `keymap.bind("Primary+S", …)` (a chord to an action),
>    `drag.draggable(row).bind(|| …)` (a region to the node that renders it).
> 2. `Transition::on(x)` and `value.animated(t)` are two spellings of one non-recalling operation, and
>    `use_transition` is that same operation *plus* recall. The difference — whether the cell survives
>    a rebuild — is invisible at the call site today. Renaming the two halves separates what they do:
>    `.bind` recalls, `.drive` does not.
> 3. `on` currently means three unrelated things (`Transition::on`, the `on_*` event props, and the
>    roadmap's proposed `on:` namespace). One word, one meaning: **`on` is a callback that fires.**
>
> **What stays `use_`, and why.** Nineteen hooks have no subject: they read or write the ambient scope
> (`use_window_size`, `use_frame_clock`, `use_effect`, `use_async`, `use_motion_config`, …). `use_` is
> load-bearing on exactly those: it says *this line claims a hook slot*, so inserting a line above it
> changes identity and reordering two of them is a bug. A hook that claims no slot but claims a
> subject is a method instead. The full 36-row inventory lives in `dsl-change.md` §6.

- [ ] 🧭 **`Transition::playback(from, to)`, and gates as a chain ending in `bind`.** The two
    remaining transition hooks become methods. `use_gated_transition(transition, base, assignments,
    default)` — four positional arguments, a `Vec` of pairs — becomes `.gate(state, value)` repeated,
    with the `.initial(…)` replacing `default` and `None`-for-base disappearing into "you did not set
    one".
  - Why: the gate record is `(Rc<dyn Fn() -> bool>, Prop<f32>)` (`anim/gate.rs:10`); a method takes
    exactly those two, so the pair stops being a tuple and starts being a sentence.
  - Where: `reactive/hooks.rs:750` (`use_playback`), `anim/gate.rs:25`; the two `use_gated_transition`
    call sites; `anim/transition.rs` gains `gate`/`initial`.
  - Gate: gate resolution still means *last active condition wins, else base, else initial* — one test
    per branch; `ExitRun::start`/`start_entered` (`dsl/presence_exit.rs:50,73`) keep their signature
    in this item and are picked up by `roadmap/signatures.md`'s chain item.

  ```rust
  // before — four arguments, the third a Vec of tuples, and None meaning "no base"
  let track = use_gated_transition(spring, None, vec![(hovered_fn, 0.0.into())], 0.0);
  let (v, ctl) = use_playback(Transition::ease(0.4, Ease::OutCubic), 0.0, 1.0);

  // after — the gates are the chain, the initial value is set, the terminal claims the slot
  let track = spring.initial(0.0).gate(hovered, 0.0).gate(pressed, 6.0).bind();
  let (v, ctl) = Transition::ease(0.4).out_cubic().playback(0.0, 1.0);
  ```

- [ ] 🧭 **The two bare-`bind()` tails, and the two hooks that should not exist.** `use_drag(spec)`
    and `use_scroll_tracks(init)` have no subject *argument* — the spec is the subject — so they read
    `spec.bind()` / `init.bind()`, where bare `bind()` means what `bind_ref` means: claim this node's
    slots. `use_layout_id(id, target, handle, spring)` is deleted (its `spring` is accepted and
    ignored, and the engine glides a moved box itself), and `use_format_computed` is deleted (it
    duplicates `computed!`).
  - Why: four fewer ways to say "state for this node", and the two deletions are duplicates of an
    engine feature and a macro that already exist.
  - Where: `riode-elements/src/drag_value.rs:118`, `scroll/tracks/hook.rs:17`,
    `riode-core/src/dsl/layout_id.rs:53`, `reactive/fmt.rs:63`.
  - Gate: the four names appear nowhere; `cargo lint`'s `manual-layout-motion` rule still passes on
    the tree (it warns on `use_layout(`, and the deletion must not leave a call site behind).
  - Needs: the decision on whether bare `.bind()` reads as one meaning or two. If it reads as two,
    the two hooks keep `use_` and this item shrinks to the two deletions.

- [ ] 🧭 **`on` means a callback fires: the `on:` namespace replaces the `on_*` props.** The group
    schema carries 22 `on_*` properties, half of them a `_handled` twin of the other half
    (`macros/src/schema/group.rs:90-112`). One prop takes a closure whose return type decides: `()` is
    `Propagation::Continue`, `Propagation::Handled` stops the bubble.
  - Why: `on_pointer_down` and `on_pointer_down_handled` are one event with two names, chosen before
    the handler's return type could express it. The colon is also the only way an event reads as a
    namespace rather than as a prop that happens to start with `on`.
  - Where: `macros/src/schema/group.rs` (the property table), every `on_*` setter, the event tests in
    `riode-elements/tests/`, and `roadmap/animation-triggers.md` (which already writes `on:pinch`).
  - Gate: `grep -rn "on_pointer\|on_click\|on_key" crates examples documentation/src` finds only the
    `on:` spelling (verified for both spellings by
    `crates/core/riode-elements/tests/event_name_probe.rs`: kebab and underscore reach one setter); a test per event proves a `()` handler continues and a `Propagation::Handled`
    handler stops; the `_handled` props are gone from the schema.
  - Needs: the handler's return type on the `on:` props — this is the collapse's only real design
    question, and it must be settled before the setters are rewritten.

  ```rust
  // before — one event, two props, and the difference is a suffix
  <g on_pointer_down={move |e: &PointerEvent| press(e)} />
  <g on_pointer_down_handled={move |e: &PointerEvent| press_and_stop(e)} />

  // after — one prop, the return type decides, and the namespace is the colon
  <g on:pointer_down={move |e: &PointerEvent| { press(e); Propagation::Handled }} />
  <g on:pointer_down={move |e: &PointerEvent| press(e)} />
  ```
