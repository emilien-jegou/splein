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
