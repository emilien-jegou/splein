# hooks.md — a hook that takes a value is a method on that value

> **The feature.** One verb for "this value lives with this node": `<subject>.<method>(…)`. `.bind(x)`
> recalls a slot in the component, `.drive(x)` does not, and `on` is reserved for events. The whole
> surface, every hook in one listing, is `dsl-change.md` §6; this file is what is left to build. The
> **page** work is not here — it is queued in `roadmap/documentation.md`, under *Queued from features*,
> because a site page is written once for every feature that touched it.
>
> **Landed 2026-12-07:** `Transition::playback(from, to)` (the runtime-taking body is
> `playback_on`), gates as a chain — `Transition::gates(fallback).gate(cond, value)….bind()` replaces
> `use_gated_transition`'s four positional arguments and its `Vec` of tuples — `DragSpec::bind`,
> `ScrollTrack::bind`, and `FlipHandle::shared_from` for the shared-element hand-off (the one arrival
> the engine cannot diff), so `use_drag` / `use_drag!` / `use_scroll_tracks` / `use_layout_id` /
> `use_format_computed` are gone. `ElementRef::viewport_progress` / `in_view` / `flip` / `follow`
> (the ref is the query object, so the question is a method on it), `VelocityExt::velocity` on any readable
> `f32`, `ScrollInfoExt::scroll_info` on an offset, `VariantsExt::variants` on a state, and the free
> functions behind them are private helpers named `*_hook` — a hook that takes a value is a method
> on that value, and there is no longer a public function that says its subject twice.
>
> Earlier: `Transition::drive` (the non-recalling form, was `on`),
> `Transition::bind` (the hook, was `use_transition`), `Transition::animate` / `Spring::animate`
> (was `use_animated` / `use_spring`), the `.drive(transition)` sugar on any readable, and the
> `hook-subject` lint rule that names the method form at every remaining site. `Spring` answers all
> three verbs through one `transition()` conversion, so "a spring is a transition" is stated once.
> What is left below is the last item: the `on:` namespace.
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
