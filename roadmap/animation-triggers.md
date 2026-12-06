# animation-triggers.md — the motion that something other than a state change starts: layout, gestures, scroll, stagger

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Split from `animation.md`, which owns the motion API proper: tweening, easing, springs, the
declarative phase props, presence and the control handles. What is left here is the other half of the
motion layer — the things that *start* an animation without a `set` on a signal: a layout change, a
gesture, a scroll offset, a stagger. The grammar the prop work needs is `roadmap/dsl.md`; scroll
*publication* is `roadmap/scroll.md`; the engine half is `roadmap/animation-engine.md`.

**The decisions that bind this file are stated once, at the end of `roadmap/animation.md`.** Read them
there — a rule copied into two files is a rule that drifts.

Paths below are relative to `crates/core/riode-core/src/` unless they start with `crates/`; `macros/`
means `crates/core/riode-elements/macros/` (there is no root `macros/`).

## Gestures

- [ ] 🧭 **Two-pointer gestures, and a drag that starts on another element.** The drag phases are
  already channels — `on:drag_start`/`on:drag_step`/`on:drag_end` in the group event table, with
  `DragInfo`'s `position`/`delta`/`velocity`/`held` — so a one-pointer pan needs nothing. What is
  absent is any notion of a *second* pointer: `input/` tracks one, `PointerEvent` has no count, so
  there is no `on:pinch`, no `on:pan` carrying a centroid and a scale, and no `use_drag_controls`.
  `ReorderState::grab`/`drag`/`release` (`dsl/reorder.rs`) stays the reorder-shaped equivalent of a
  drag handle, not a general one.
  - Why: a trackpad pinch or two-finger pan is the only zoom a shell has, and a drag handle, a slider
    knob and "drag from the label" still need a drag captured by the element that owns the value.
  - Where: `crates/core/riode-core/src/input/tracker.rs`, `input/event.rs` (`DragInfo`),
    `crates/core/riode-elements/macros/src/schema/group.rs`, `crates/ui/riode-input/src/`,
    `riode-core/src/dsl/reorder.rs` (the shape to generalise).
  - Gate: a two-finger fixture reports a scale and a delta with the pointer centroid, and a gesture
    starting on two nodes reports to their common ancestor; a pointer-down on one node starts a drag
    whose motion lands on another, and release clears it.

  ```rust
  // before — nothing: the two pointers are tracked by hand off raw events
  let pts = use_signal(Vec::<Point>::new());
  <g on:pointer_down={move |e: &PointerEvent| pts.update(|p| p.push(e.position))}
     on:pointer_move={move |e: &PointerEvent| span.set(spread(&pts.get(), e.position))}>

  // after — the gesture exists, with the centroid and the scale it means
  <g on:pinch={move |p: &PinchInfo| zoom.set(p.scale)}>
  ```

- [ ] 🐛 **Reorder's unported edge cases.** *(The keyboard half landed 2026-12-07:
  `ReorderState::nudge(label, delta)` is the no-pointer reorder — arithmetic on the current slot,
  clamped to the list, committing through `move_row` so `on:reorder`, the revision bump and the
  displaced rows' FLIP are the drag's own. `move_row` now answers the `ReorderMove` it made, or
  `None`. Gate: `dsl/reorder_tests.rs::a_keyboard_nudge_moves_the_row_with_no_pointer`.)* What is
  left: the reorder-side half of edge autoscroll — the crawl policy is landed and public
  (`riode_input::drag_autoscroll`, over `riode-elements/src/scroll/autoscroll.rs`) and nothing in
  the tree calls it, so a reorder list longer than its viewport cannot scroll while a row is held;
  and nested interactive controls inside a row, where a press belongs to the control and not to
  the grab.
  - Why: a reorder list longer than its viewport is the first real use, and these are where the DOM
    implementations' bugs live.
  - Where: `crates/ui/riode-input/src/autoscroll.rs` (the wiring, which cannot live in
    `riode-core` — core cannot name `ScrollHandle`), `crates/core/riode-core/src/dsl/reorder.rs`,
    `dsl/reorder_tests.rs`.
  - Gate: a dragged row within one row-height of the edge crawls the container *and* still targets
    the right slot — the pointer's centre has to be re-read in the scrolled content's coordinates,
    which is the part that is easy to get wrong; a press on a control inside a row does not start a
    grab.

## Scroll-driven motion

Scroll values are read, never owned: the axis keeps the retarget and the velocity, and a scroll change
in `crates/` wins any disagreement.

- [ ] 🧭 **A declared scroll-driven timeline.** The CSS-parity form — `from=` plus `timeline="view entry
  cover 40%"` on the element — is not in the group schema, and neither is `scrub_view`. The
  lowerings all exist (`use_viewport_progress` + `scrub_with`), so nothing is declared.
  - Why: the declarative form needs no Rust at the call site, and it is the only version a designer
    can read.
  - Where: `macros/src/schema/group.rs`, `dsl/group_def.rs`, `anim/scrub.rs`, `reactive/viewport.rs`.
  - Gate: the props compile, lower to those two, and a scrubbed timeline asserts at any fraction.

  ```rust
  // before — the declaration does not parse: the binding is Rust at the call site
  let p = use_viewport_progress(&r);
  let _hold = scrub_with(timeline().then(0.0, 1.0, t, move |v| o.set(v)).play(), p, Scrub::Smooth(0.3));

  // after — declared on the element, read by a designer, no Rust at the call site
  <g from="opacity 0" timeline="view entry cover 40%" transition={spring} />
  ```
