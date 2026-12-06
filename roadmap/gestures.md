# gestures.md — the named gesture: what a pointer, a touch and a key can start

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The engine publishes one occurrence per input *fact*: a press, a move, a wheel delta, a key. That
layer is complete and it is not what an app author writes. What is missing is the layer above it —
the recognisable gesture, named instead of derived. `on:drag-*` is the one gesture that exists (a
press that passed the threshold, carrying position, delta and velocity), and it is the shape every
item here copies: one prop, one payload, one phase.

Two rules bind the file:

- **A gesture reports what the samples cannot.** `swipe` is not `drag` again; it is the
  *commitment* a gesture's end makes. A gesture that only renames a sample stream does not earn a
  prop.
- **A gesture's life is `GesturePhase`** — `Started` / `Moved` / `Ended` / `Cancelled`, the one enum
  the wheel already reports. A second four-variant copy with the same shape is the duplication this
  project removes, not adds.

Paths below are relative to `crates/core/riode-core/src/`. The vocabulary is
`input/event.rs`; the recogniser is `input/tracker.rs`; dispatch is `input/router.rs`; the `on:`
member list is `crates/core/riode-elements/macros/src/schema/namespace.rs`.

**What each platform can actually deliver** (verified against `winit 0.29`'s `event.rs`, and this is
what decides which items are engine work and which are platform work):

| Platform fact | Reaches the engine as |
| :-- | :-- |
| two-finger scroll (both axes, with phases) | `MouseWheel { delta, phase }` — already `on:wheel` |
| two-finger pinch (macOS) | `TouchpadMagnify { delta, phase }` — **per-event delta, not cumulative** |
| two-finger rotate (macOS) | `TouchpadRotate { delta, phase }` — same shape |
| force press (macOS Force Touch) | `TouchpadPressure { pressure, stage }` |
| touch screen contacts (iOS, Windows, Web, Android) | `Touch { id, phase, location, force }` |
| three/four-finger swipe, pinch, hold | **nothing** — `zwp_pointer_gestures_v1` on Wayland, `WM_GESTURE` on Windows, and the compositor owns them |
| smart magnify (macOS double-tap, two fingers) | `SmartMagnify` — a bare notification |

## The gestures

- [ ] 🧭 **`pinch`: two contacts, one event — and a pan and a twist are the same event.** Highest
  priority of the file, and the item that unblocks the rest: nothing multi-contact exists today
  (`input/tracker.rs` tracks one position, one press, one capture).
  - Payload: `PinchInfo { position, scale, rotation, delta, phase, contacts }` — `position` is the
    centroid, `scale` and `rotation` are **cumulative since the gesture started** (1.0 and 0 at
    start, which is what a handler wants and what a per-frame delta would make it recompute),
    `delta` is this sample's centroid movement, `contacts` is how many pointers are down.
  - A **two-finger pan is `scale == 1.0`** and a **twist is `rotation != 0`**: three behaviours, one
    event, because they are three readings of the same two points. A separate `on:pan` would be
    `on:drag-*` again with a different finger count.
  - Two sources must feed it: **synthetic contacts** (touch samples, where the engine computes the
    geometry from two `PointerId`s) and **platform deltas** (macOS `TouchpadMagnify`/`TouchpadRotate`,
    where the OS gives per-event increments and no positions). The recogniser therefore accumulates;
    it does not assume two live points.
  - A third contact must not change the geometry — the first two own the gesture, which is every
    platform's rule.
  - Why: a trackpad pinch is the only zoom a shell has, and a two-finger pan is how a trackpad
    scrolls a canvas that is not a viewport.
  - Where: `input/event.rs` (`PinchInfo`), `input/gesture.rs` (new — the recogniser), `input/tracker.rs`
    (contacts), `input/router.rs` (dispatch to the common ancestor of both press targets),
    `input/handlers.rs`, `crates/core/riode-elements/src/group/handlers.rs`, `schema/namespace.rs`.
  - Gate: a two-contact fixture reports a scale above 1 and a centroid that stays put; two contacts
    that move together report `scale == 1` and the movement in `delta`; a quarter turn reports
    `rotation == π/2`; a gesture whose fingers land on two sibling rows fires once on their common
    ancestor and never as a click or a drag; a third finger changes nothing.

  ```rust
  // before — hand-rolled from two pointer streams that cannot be told apart
  <g on:pointer-down={…} on:pointer-move={move |e: &PointerEvent| span.set(spread(&points, e.position))}>

  // after — one gesture, three readings, named on the box
  <g on:pinch={move |p: &PinchInfo| { zoom.set(p.scale); turn.set(p.rotation); pan.set(p.position); }}>
  ```

- [ ] 🧭 **`swipe`: the two-finger flick, and the one-finger one — the commitment at the end of a pan.**
  Fired **once**, at `GesturePhase::Ended`,
  when the gesture's speed passed a threshold — carrying `SwipeInfo { direction, distance, velocity,
  contacts }`. `direction` is one of four (not eight: a diagonal flick is a sloppy flick, and the
  web's `scroll-snap` reasoning applies), normalised so that a two-finger swipe and a one-finger
  flick are the same word — which is what lets one handler serve a timestamped list on a trackpad
  and a photo strip on a phone.
  - Not a per-frame stream: that is `drag-step` and `pinch`. A swipe is the *decision*, and the
    engine is the only layer that can make it once instead of per handler.
  - Platform caveat, recorded so nobody expects magic: a **two-finger trackpad swipe usually arrives
    as a wheel streak**, because the compositor owns the gesture and forwards axis deltas. `on:wheel`
    already reports that (with phases, and the snap landing now built on it). `swipe` covers touch
    screens and any platform that forwards gesture deltas.
  - Why: "flick left for the next page" is the most-written gesture in a shell app, and today every
    one of them re-derives it from `DragInfo::velocity`.
  - Where: `input/event.rs`, `input/gesture.rs`, `input/tracker.rs` (release velocity already
    exists), `input/router.rs`, the `on:` member list.
  - Gate: a fast drag released leftwards fires one `swipe` with `direction: Left`; a slow one fires
    none; a two-contact flick fires one with `contacts: 2`; a swipe that ends in `Cancelled` fires
    none.

  ```rust
  // before — every card re-derives the same threshold from the release velocity
  <g on:drag-end={move |e: &DragInfo| if e.velocity.x < -800.0 { next() }} />

  // after — the decision is the engine's, the handler names what it means
  <g on:swipe={move |s: &SwipeInfo| if s.direction == Direction::Left { next() }} />
  ```

- [ ] 🐛 **`pointer-cancel`: an abandoned gesture says so.** `PointerTracker::cancel_gesture()` runs
  when the window loses focus or a compositor grabs the pointer, and it fires **nothing** — so a row
  that follows the pointer keeps a capture it can never learn to drop, and a pressed view stays
  pinned to a position the pointer abandoned.
  - This is a correctness bug before it is a feature: the state is already cleared, only the report
    is missing.
  - Payload: `CancelInfo { position }` (where the pointer was), fired on the captured node's chain.
  - Where: `input/event.rs`, `input/router.rs` (`cancel_pointer_gesture`), `input/handlers.rs`,
    the `on:` member list.
  - Gate: a drag in flight, then a cancel, fires `pointer-cancel` once on the captured node and
    leaves no capture, no pressed axis and no click armed.

- [ ] 🧭 **`context-menu`: a secondary press, named.** Today it is
  `on:pointer-down` plus `if e.button == PointerButton::Secondary`, which every app writes and some
  write twice. One event, `ContextInfo { position }`, fired on the secondary press (not release:
  the menu must open where the press landed, and a long hold must be able to move it).
  - Why: the context menu is a platform convention, not an app decision, and the press/release
    ordering it implies is exactly the thing to state once.
  - Where: `input/router.rs` (`handle_press`), `input/handlers.rs`, the `on:` member list.
  - Gate: a secondary press fires `context-menu` once at the press position; a primary press never
    does; a secondary press inside a drag does not double-fire.

- [ ] 🧭 **`long-press`: held, without moving.** Fired once when a press has been held longer than a
  threshold **and** has not crossed the drag threshold; cancelled by movement past it, by release,
  and by a cancel. Payload `LongPressInfo { position, duration }`.
  - Why: the timer is the part hand-written versions get wrong — a timeout armed in `on:pointer-down`
    survives the pointer moving away, and the row then "long-presses" after the user dragged it.
    Owning the arm *and* the disarm is what makes it a gesture.
  - The platform's own **hold** gesture (`libinput`'s, and the one every compositor binds to
    "move the window" or "peek at the desktop") is the *multi-finger* version and is not this item:
    it is compositor-owned, and it is covered by the deferral below. What is asked for here is the
    one-contact hold an app can own.
  - Where: `input/tracker.rs` (a cheap deadline check on the frame that already ticks), `input/router.rs`,
    `input/event.rs`, the `on:` member list.
  - Gate: a still press past the threshold fires once; a press that moves past the drag threshold
    fires none; a release before the threshold fires none; two presses fire twice.

- [ ] 🧭 **`key-up`: a key release the app can see.** Only `on:key` (a down, repeated) exists, so a
  hold-to-peek overlay, a walk that stops when the key lifts, and a shortcut layer that wants the
  full chord cannot be written.
  - Payload: `KeyEvent` with a `pressed: bool` — or a second `on:key-up` member taking the same
    `KeyEvent`. One payload, one walk, the same `Propagation` rule.
  - Where: `input/keyboard.rs` (`KeyEvent`), `input/router.rs` (`dispatch_key`), the `on:` member list.
  - Gate: a down then an up fires `key` then `key-up` on the focused node; a repeat fires `key`
    only; a modifier held across both reports the same modifiers.

- [ ] 🧭 **`focus` / `blur`: the router owns focus and reports none of it.** Focus lands through
  `focus_request` and styling reads the `FOCUSED` axis bit, so a box can *look* focused but no
  handler can hear it — an input that opens a picker on focus, an accessible announcement, a
  "clicked away" commit every one of them hand-rolls by watching a signal instead.
  - Payload: `FocusInfo { focused: bool }`, or two members `on:focus` / `on:blur` over the same
    payload. Verify first whether the axis bits already expose a callback path — if they do, this
    item shrinks to naming it.
  - Where: `input/router.rs` (`set_focus`), `input/handlers.rs`, the `on:` member list.
  - Gate: focus moving from A to B fires blur on A and focus on B, in that order; focusing an
    already-focused node fires nothing; a node purged while focused fires blur before it goes.

- [ ] 🧭 **A tap is a tap whatever the finger count: `ClickInfo::contacts`, and the smart zoom for
  free.** macOS's "smart zoom" — a double-tap with two fingers on the trackpad — has no standard
  event anywhere (`winit` reports it as a bare `SmartMagnify`, Wayland and Windows do not produce it
  at all), and adding a `smart-zoom` prop for one platform's double-tap would be a name to maintain
  for a gesture the vocabulary already almost has.
  - What it actually is: **a click burst with two contacts**. `ClickInfo` already carries
    `click_count`, and the burst machinery (expiry, per-target reset, the drag that breaks a burst)
    is already correct. The one missing dimension is how many fingers were down, so the payload
    grows `contacts: u8` — 1 for a mouse click, 2 for a two-finger tap, 3 for a three-finger one —
    and every N-finger tap in the world is the same event with a different count.
  - Why: it is the same rule as `pinch` (three readings, one event). A named prop per finger count
    is exactly the proliferation this file exists to avoid, and it also gives two-finger tap, which
    every trackpad user expects to be a secondary click.
  - Where: `input/event.rs` (`ClickInfo`), `input/tracker.rs` (the burst count is per *contact set*
    now, not per node), `input/router.rs`, `crates/core/riode-elements/src/group/handlers.rs` if the
    payload type changes.
  - Gate: a two-finger double-tap reports `click_count: 2, contacts: 2`; a mouse double-click reports
    `1`; a two-finger tap that moves past the threshold is a drag and fires no click; a
    three-finger tap reports `3`.

  ```rust
  // before — smart zoom has no event, and a two-finger tap is a right click by convention only
  <g on:pointer-down={move |e: &PointerEvent| if e.button == Secondary { … }} />

  // after — one payload, N fingers, one burst rule
  <g on:click={move |c: &ClickInfo| match (c.click_count, c.contacts) {
      (2, 2) => toggle_zoom(),          // macOS smart zoom, on any platform that can tap twice
      (1, 2) => open_menu(c.position),  // a two-finger tap, which every trackpad user expects
      _ => {}
  }} />
  ```

- [ ] 🧭 **A pen is not a mouse in proximity: `PointerKind`, and hover before contact.** A stylus
  hovering 5 mm above the glass reports a position with **no button and no contact**, and the engine
  cannot tell that from a mouse resting over a box: `PointerEvent` has no device kind, so a drawing
  app cannot show a brush preview as the pen approaches, an eraser end reads as the same pen, and a
  tablet that reports hover pressure has nowhere to put it.
  - What it is: `PointerKind { Mouse, Pen, Touch }` on `PointerEvent` (default `Mouse`, so nothing
    that exists today changes), and hover is already the right *life* — `on:pointer-enter` /
    `on:pointer-leave` fire from position alone, so a pen in proximity needs no new phase, only the
    kind to say what entered. `force: Option<f32>` rides along for the platforms that report hover
    pressure (`Touch::force`, `TouchpadPressure`).
  - Why: the alternative is a `proximity` event family, and it would duplicate enter/leave for the
    one thing that is actually different about a pen — its identity.
  - Platform note, recorded as fact: proximity is a **pen/tablet** capability. `winit` reports touch
    and pressure but has no proximity event, so on the current bridges a hovering pen arrives as an
    ordinary `CursorMoved` and the kind has to come from the platform layer (X11/Wayland tablet
    protocols, Windows pointer types, macOS `NSEventSubtype`). That work has no gate this repo can
    run; the vocabulary half does, and it is what this item is.
  - Where: `input/event.rs`, `input/tracker.rs`, `input/router.rs`, and the platform bridges when
    they can say more than "a pointer".
  - Gate: a fixture declaring `PointerKind::Pen` fires enter then leave on the hovered node with no
    contact and no click; a mouse fixture reports `Mouse`; `force` is `None` when the platform has
    none, and a handler cannot tell a pen hovering from a pen pressing except by `force` and the
    press phases.

  ```rust
  // before — a pen approaching is indistinguishable from a mouse over the box
  <g on:pointer-enter={move |h: &HoverInfo| preview.set(Some(h.position))} />

  // after — the kind is on the event, so the preview is a pen's preview
  <g on:pointer-enter={move |h: &HoverInfo| if h.kind == PointerKind::Pen { preview.set(Some(h.position)) }} />
  ```

## Deferred

- [!] 🧭 **Three- and four-finger gestures: swipes, pinches, holds, taps.** The compositor owns them
  — Hyprland binds them to workspaces and `expose` before a client ever sees them — so an engine
  event would be a promise the platform does not keep. The cheap half is already planned: `PinchInfo`
  and `SwipeInfo` carry `contacts`, so the day a platform forwards a three-finger pinch it is a
  recogniser change, not a vocabulary change. Picking it up needs `zwp_pointer_gestures_v1` bound in
  `crates/platforms/riode-platform-wayland`, which is platform work with no gate this repo can run.
