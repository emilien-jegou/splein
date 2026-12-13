# windows.md — the halves of "more than one window" that are still open

The first two halves landed: a window registry in the event loop (one `WindowSlot` per declaration,
every event routed by the surface it names) and a declared window a view can ask for
(`App::config().window(key, options, root)`, `use_window().show(key)` / `.hide(key)` / `.is_open(key)`
/ `.open()`). A window's root runs in its own reactive runtime, because every hook-visible ambient —
the viewport, the focus tree, the clipboard mirror — is per window, and two windows on one runtime
would answer `use_window_size()` with whichever window resized last.

Two things remain, and they are not the same work: a popup the platform draws outside the parent
window, and extensions that know which window they are running for.

## p2

- [ ] 🧱 **A popup past the native surface** — a menu, a combobox list or a tooltip that may extend
      past the parent window's edges. On Wayland this is `xdg_popup` with a positioner whose
      constraints say which edges must stay inside; the parent owns the grab, so dismissal is the
      protocol's job, not the app's.
  - Why: a dropdown clipped at the window edge is the most-reported layout bug in every toolkit, and
    portals escape the *scene* clip, not the surface.
  - Where: `crates/platforms/riode-platform-wayland/src/` (a popup surface beside the layer sessions
    and the window sessions), plus a `SurfacePolicy`-style enum the app chooses.
  - Done 2026-12-22, everything but the surface itself: the loop opens a popup on request, draws it
    on its own surface, dismisses it on `Gone` without touching its window, and takes it down with the
    window — `runner/popup_fake_tests.rs`, and `roadmap/platforms.md` carries the detail of the
    satellite engine and the `use_window().popup(…)` door. What remains here is `xdg_popup` in the
    Wayland crate, and the leaf's two missing wires (closing on unmount, reporting a dismissal) that
    `roadmap/platforms.md` records.
  - Gate: the developer opens a menu near the bottom edge of a short window and it draws outside it.
  - Needs: nothing. **Decided 2026-12-21 by the owner: Wayland only, and no winit story is planned.**
    So the Wayland backend implements it and the winit runner *refuses the declaration by name* rather
    than drawing a clipped menu and letting the author discover the limit from a picture. One item, and
    it serves both `missing-features.md` rows — a menu and a tooltip differ only in whether the popup
    takes a grab, and the grab is the parent's either way.

## p3

- [ ] 🧱 **Extensions and devtools per window** — `Vec<Box<dyn AppExtension>>` is process-wide, and
      `AppExtension::on_event` takes a `&WindowEvent` with no window id. Two facts follow: idle work
      and `on_idle` land in one window (the main one, or the first still open), and a hot-reload code
      swap reaches whichever engine is asked first and queues nothing for the rest.
  - Why: a status extension that draws once must draw in one window; an inspector panel that follows
    the wrong window is worse than no inspector. And with two windows open, a code swap silently
    updates only one of them.
  - Where: `app/extension.rs` (the trait), `app/runner/windows.rs` (`settle`, `route`).
  - Gate: the extension count per window is the slot's, not the process's — and a swap reloads both.

## p4 — decided, recorded

- **A window's runtime is its own.** The alternative (one runtime, keyed viewport/focus signals)
  would put a window id into the reactive graph, which is the one place in the engine that is
  deliberately window-agnostic.
- **A window is declared, not created at runtime.** `window(key, …)` is a config entry, so the set of
  roots is fixed at boot and every root is a `Fn() -> impl IntoElement` the compiler checked. An
  arbitrary "open this element in a new window" door would let a view move a subtree across a runtime
  boundary, and every handle in it belongs to the old one.
- **Windows are opened lazily**, and `key` is the identity. A declared window costs nothing until
  `show()` asks for it: `winit` hands out the window target inside the loop and nowhere else, so a
  window cannot be built before the loop starts — which settles the question the eager alternative
  raised, without a policy decision. The costs are the ones lazy always has: the first open pays the
  engine's boot (a device and a UI build) and `show()` cannot fail visibly, so `is_open` is the fact a
  view reads rather than a return value that promises a window.
- **A closed window starts fresh.** Its slot owns its engine, whose engine owns its runtime, so
  closing drops the hook state, the tickers and the signals together. Reopening re-reads the source
  instead of restoring a half-typed form.
