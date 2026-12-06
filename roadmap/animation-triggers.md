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

- [ ] 🐛 **Reorder's unported edge cases.** `ReorderState` covers "drag past a slot" and "equal slots do
  nothing" (`dsl/reorder_tests.rs:101`, `:145`). Missing: the reorder-side half of edge autoscroll —
  the crawl policy is landed and public (`riode_input::drag_autoscroll`, over
  `riode-elements/src/scroll/autoscroll.rs`) but `dsl/reorder.rs` never calls it — plus non-pointer
  (keyboard/grid) reordering, nested interactive controls inside a row, and a reorder that composes
  with a layout tree.
  - Why: these are where the DOM implementations' bugs live, and a reorder list longer than its
    viewport is the first real use.
  - Where: `crates/core/riode-core/src/dsl/reorder.rs`, `dsl/reorder_tests.rs`,
    `crates/ui/riode-input/src/autoscroll.rs`.
  - Gate: a dragged row within one row-height of the edge scrolls the container and still targets the
    right slot; a keyboard fixture moves a row with no pointer.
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

- [ ] 🧭 **Scroll release behaviours: latch a reveal, snap a timeline.** `use_viewport_progress(ref)
  .map(|v| v >= 0.3)` has no `.once()`, so a reveal un-reveals on scroll-up; and nothing retargets a
  scrubbed timeline's progress to the nearest label when the wheel stops — the stop is reportable
  now (`WheelInfo::phase`, `ScrollPhase::Ended`) and no consumer reads it.
  - Why: reveal-on-enter-once and snap are what make a scroll story feel authored rather than
    scrolled, and both are pure consumers of machinery that exists (the labels are already one
    `Vec<(String, f32)>` on the builder).
  - Where: `reactive/viewport.rs`, `anim/gate.rs`, `anim/scrub.rs`, `anim/position.rs`,
    `crates/core/riode-core/src/input/event.rs` (`ScrollPhase`).
  - Gate: scrolling past the threshold then back leaves the gate latched, and a second mount starts
    clean; a wheel-stop between two labels lands on the nearer.

  ```rust
  // before — the gate re-reads the viewport every frame, so scrolling back un-reveals
  let shown = use_viewport_progress(&r).map(|v| v >= 0.3);

  // after — latch it once, and let the stopped wheel land on the nearer label
  let shown = use_viewport_progress(&r).map(|v| v >= 0.3).once();
  scrub_with(handle, progress, Scrub::Snap);
  ```

## Stagger

- [ ] 🧭 **The grid form and per-item value closures.** `Stagger` (`anim/stagger.rs`) is 1-D by design
  and documented so: `count`, `delay`, `StaggerFrom::{First, Last, Center}`. A two-dimensional
  distance-from-centre grid and per-item values computed at animation start are both absent.
  - Why: a wall of cells staggering from the centre is the grid case; per-item values are what let
    one builder call place N different targets.
  - Where: `anim/stagger.rs`, `anim/timeline_seq.rs` (`TimelineBuilder::stagger`).
  - Gate: a rows×cols grid with `from: Center` produces the expected per-index offsets; a per-item
    closure is evaluated at play time, not at declaration (assert with a counter).

  ```rust
  // before — 1-D by design: a grid's centre distance is faked with an index map
  let s = Stagger::new(rows * cols, 0.05).starting_from(StaggerFrom::Center);

  // after — the distance is two-dimensional, and a target can be computed per item
  let s = Stagger::grid(rows, cols, 0.05, StaggerFrom::Center);
  ```

- [ ] 🐛 **The element-site stagger spelling is the one the grammar already has.**
  *(Owner's call, 2026-12-07: `enter="… stagger <secs>"`, not a three-argument `Enter::stagger(i,
  delay, transition)` constructor — a constructor that takes the index, the delay and the transition
  is exactly the argument pile this file removes, and the index is not the author's to pass.)*
  The phase grammar landed `stagger <secs>` (2026-12-07) and the engine applies it by child index,
  so the declaration form should already work inside `<for>`; what is unverified is that it does,
  and that it matches the builder's `Stagger` output.
  - Why: inside `<for>` the index exists, and the author should not have to name it. If the element
    form needs the index handed to it, the grammar is not doing its job.
  - Where: `riode-core/src/dsl/presence.rs` (the `stagger` word), `anim/stagger.rs` (the builder
    form it must match), `macros/src/schema/group.rs` (nothing to add — the prop is `LITERAL` now).
  - Gate: a `<for>` of five rows with `enter="opacity 0 stagger 0.04"` produces five offsets of
    `index * 0.04`, matching `Stagger`; if it does not, the element form is the bug to fix, not a
    constructor to add.

  ```rust
  // before — `index` is in scope, but the element form has no constructor to take it
  <for row in rows key={|r| r.id}>
      <g enter="opacity 0" />

  // after — the index-in-scope form lowers to one Stagger offset per item
  <for row in rows key={|r| r.id}>
      <g enter={Enter::stagger(index, 0.05, t)} />
  ```
