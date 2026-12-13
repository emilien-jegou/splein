# drag-out.md — carrying a drag out of the window, and what is still missing

**What landed (2026-12-21).** A view asks with `use_drag_out()`: `.files(paths)` or `.text(str)`
queues a payload on its runtime, and the Wayland layer-shell host starts the drag at the serial of the
pointer press that asked for it (`wl_data_device.start_drag`), then serves whatever MIME type the
receiver requests by writing it into the pipe the compositor handed over. Files travel as RFC 2483
`text/uri-list` (plus the GNOME `x-special/gnome-copied-files` spelling, which states the action), text
as UTF-8. The encoding lives in core (`input/drag_out.rs`, so the wire format is one decision), the
protocol objects in `riode-platform-wayland` (`drag_out.rs`, `host.rs`, `handlers.rs`).

Two facts decided the shape, and both still constrain what comes next:

- **A drag begins at a serial**, which exists only inside the pointer event that created the implicit
  grab. So the payload is a *request* the host drains during that same dispatch — never from a frame,
  never from an effect.
- **`winit` has no drag source at all** — no `start_drag`, no data source, no serial. An ordinary riode
  window reports the request and drops it. This is not a gap in riode; it is a gap in `winit`, and the
  honest answer is to say so in the page rather than to fake a within-app drag.

## p1

- [ ] 🧱 **A result a view can read** — the compositor says which action the receiver settled on
      (`wl_data_source.action`) and whether the drop happened at all (`dnd_dropped`, `dnd_finished`,
      `cancelled`). All four are currently logged, so an app cannot tell "moved to the file manager"
      from "the user changed their mind".
  - Why: a *move* gesture has to delete the original, and today it cannot know whether to.
  - Where: `platform-wayland/src/handlers.rs` (`DataSourceHandler`), plus a `Signal<DragOutcome>` on
    the runtime next to the request slot (`reactive/runtime.rs`, `reactive/hooks.rs`).
  - Gate: a probe drives the four events through the head and asserts the published outcome.
  - Needs: a decision on *when* the signal resets — a fresh `files()` call is the obvious answer.

- [ ] 🧱 **A drag icon** — `start_drag(source, origin, icon, serial)` is passed `None`, so the pointer
      drags nothing visible. A drag without an icon reads as a broken click, not as a drag.
  - Why: the compositor draws whatever surface is named, and a bar or a dock dragging a *tile* needs
    the tile under the pointer.
  - Where: `platform-wayland/src/drag_out.rs` (create a tiny layer/role-less surface and upload the
    element's own paint), `session.rs` for the paint path.
  - Gate: the developer drags a chip out of the dock and sees the chip follow the pointer.
  - Needs: a cheap "paint one element into a small surface" path, which the engine does not have for
    an arbitrary size yet.

## p2

- [ ] 🧭 **Incoming drops on a layer surface** — `DataDeviceHandler` and `DataOfferHandler` are
      deliberately empty stubs, so a drag *onto* a bar or a dock is ignored. Core's `use_file_drop()`
      is wired to the winit window path only.
  - Why: a dock that accepts a dropped file is the natural pair of a dock that offers one.
  - Where: `platform-wayland/src/handlers.rs` (the offers), `session.rs` (publish into the engine's
    file-drop signal), `reactive/runtime.rs` (`set_file_drop_signal` already exists).
  - Gate: the developer drags a file from a file manager onto the dock and the view sees it.

## p3 — decided, recorded

- **The payload carries references, not bytes.** A file drag offers paths; the receiver reads the file
  itself. Copying bytes into the pipe would make a large selection a long stall and would lose the
  receiver's own permission decision.
- **An unoffered MIME type is answered with nothing.** `bytes_for` answers `None`, and `serve` closes
  the pipe without writing. The protocol has no way to say "no", and a best-effort substitution is how
  a receiver pastes the wrong thing.
- **`Copy | Move` is offered, not chosen.** Which one happens is the receiver's decision; offering only
  `Copy` would make a drag into a file manager land as a copy even when the user asked to move.
- **A drag out of an ordinary window stays unsupported** until a window backend exposes a drag source.
  `winit` does not, and a hand-rolled X11/Wayland window backend is a subsystem of its own — it is the
  same project as `roadmap/windows.md`'s popups, which also need protocol the toolkit cannot reach.
