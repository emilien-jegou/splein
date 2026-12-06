# gestures.md — the named gesture: what a pointer, a touch and a key can start

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

**Every gesture this file asked for has landed**, which is why it now holds one deferral and no
work: `pinch` (scale, rotation and a two-finger pan are one event), `swipe`, `pointer-cancel`,
`context-menu`, `long-press`, `key-up`, `focus`/`blur`, and a click whose `contacts` make every
tap in the world one event. The stories are in `status.md`'s priority list and the pages are
queued in `documentation.md`; what survives here is the platform fact that some gestures are the
compositor's, and the table that says which is which.

The engine publishes one occurrence per input *fact*: a press, a move, a wheel delta, a key. The
layer above it — the recognisable gesture, named instead of derived — is what the landed items
built, and the shape they all copy is `on:drag-*`: one prop, one payload, one phase.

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

## Deferred

- [!] 🧭 **Three- and four-finger gestures: swipes, pinches, holds, taps.** The compositor owns them
  — Hyprland binds them to workspaces and `expose` before a client ever sees them — so an engine
  event would be a promise the platform does not keep. The cheap half is already planned: `PinchInfo`
  and `SwipeInfo` carry `contacts`, so the day a platform forwards a three-finger pinch it is a
  recogniser change, not a vocabulary change. Picking it up needs `zwp_pointer_gestures_v1` bound in
  `crates/platforms/riode-platform-wayland`, which is platform work with no gate this repo can run.
