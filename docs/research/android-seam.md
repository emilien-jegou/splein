# Android against the seam — what `Host` must still answer

Research record, 2026-12-22. The item was `roadmap/platforms.md` p2, "Android's surface lifecycle,
written against the seam". Its question was not "how do we port to Android" but "if a host were
written tomorrow for a platform whose surface the OS creates and destroys around a running process,
which members of `Host` / `HostEvent` would be missing".

Written from Android's documented activity and surface lifecycle, read against
`core/riode-core/src/app/{host.rs,runner/session.rs,runner/slot.rs}`. There is no Android SDK in this
tree and no port, so every claim about the platform is from its documentation, not from a build. What
*is* from this tree is every claim about the seam, and those are the ones that decide the work.

## What the platform decides, not the app

Three facts shape everything below.

1. **The process outlives the screen.** The activity is stopped when the user leaves, and destroyed
   when the system needs the memory. State that a desktop app keeps in a window has to survive both.
2. **The drawing surface is given and revoked independently of the activity.** It arrives after the
   activity exists (`surfaceCreated`, then `surfaceChanged`), and it is taken away on pause
   (`surfaceDestroyed`). Every frame must cope with a moment where there is no surface at all.
3. **Time keeps running while the app does not draw.** A paused process still has threads, and a
   resumed one cannot assume its clocks survived.

## What the platform emits, where it lands today

| Android callback | What it means | Carried by, today | Gap |
| :--- | :--- | :--- | :--- |
| `onCreate` / the first `onStart` | an app exists; declarations are known | `AppConfig::run_on` builds the `Session` before any event | none — the session exists before the first `HostEvent` |
| `onResume`, first time | a surface will be created shortly | `HostEvent::Ready` asks for `open` | **fatal on refusal**: `open_primary` exits the process when `open` answers `None` (`lifecycle.rs`), which is the normal first state on Android |
| `surfaceCreated` + `surfaceChanged` | a drawing surface exists, at a size in physical px | `Host::open` returning `Some(surface)` | **no way to arrive late**: the surface is only obtainable inside `open`, and `open` is only called for a declaration the loop already wants |
| size change (`surfaceChanged`) | a new size, same surface | `HostEvent::Input { event: WindowEvent::Resized }` | the vocabulary is `winit::event::WindowEvent`; a non-winit host must depend on winit to say "640 × 480" |
| rotation / density change | new size, new scale factor | `WindowEvent::ScaleFactorChanged` | same gap, and the surface's `scale_factor()` is read once, in `boot::logical_size` |
| `onPause` | stop drawing, keep state | `HostEvent::Resumed` has no opposite | **missing member**: nothing says "draw nothing until I say otherwise" |
| `surfaceDestroyed` | the surface is gone; the app continues | `HostEvent::Gone { surface }` | **wrong meaning**: `Gone` *closes the window* and drops its `WindowSlot`, taking the engine, the hook state and the signals with it (`slots::close`). On Android that is a pause, not a close |
| `onStop` / `onDestroy` | the app is going away | `HostEvent::Exiting` | none for `onDestroy`; nothing for `onStop` |
| `MotionEvent` batches | one batch, several pointers, timestamps | `WindowEvent::CursorMoved` / `MouseInput` / `Touch` | **missing**: multi-pointer is `WindowEvent::Touch` with a `TouchId`, which the pointer bridge does not read (`pointer.rs` handles the mouse variants only) |
| `KeyEvent` | a hardware key | `WindowEvent::KeyboardInput` | constructible, but `DeviceId` and `ScanCode` are winit's; a host fabricates them |
| `InputConnection` / IME | committed text, composing region, cursor rect | `WindowEvent::Ime` + `Surface::set_ime_allowed` / `set_ime_area` | **shape mismatch**: the platform pushes text to the *app*, not to a surface; riode models IME as a per-surface permission and a caret area |
| back gesture / system bars | a navigation intent, and content insets | nothing | **missing**: insets are geometry the UI is laid out inside, and the app is the only one who can decide what "back" means |
| configuration change | a new `Context`, resources re-read | nothing | out of scope: `context` is a riode value, not the platform's |

## What core emits, and what Android does with it

| Core asks | Android's answer | Gap |
| :--- | :--- | :--- |
| `open(options)` — make a surface | the surface is not core's to make; the OS makes it and the app attaches a native window to it | the call is the wrong shape for a *given* surface, but answering `Some` from a cached `ANativeWindow` works — provided it can be answered **later** (see below) |
| `waker()` | a `Handler`/`ALooper_wake` on the app's own looper | none |
| `exit()` | finish the activity, or `exit(0)`; the OS may keep the process | acceptable: it stops the loop, not the process |
| `wake_after(at)` | `ALooper` timers, no control flow | none |
| `Surface::size`, `scale_factor` | `ANativeWindow_getWidth/Height`, `AConfiguration` density | none |
| `Surface::request_redraw` | `requestRender` on the view, or a frame callback | none |
| `Surface::set_visible` | window flags / view visibility | none |
| `Surface::set_cursor`, `set_title` | meaningless (defaults on the trait) | none — the defaults are why the trait has them |
| `Surface::set_ime_allowed`, `set_ime_area` | `InputMethodManager` on the activity, one connection, area in view coordinates | shape mismatch (above) |
| `refresh_rate_millihertz` | `Display.getRefreshRate()` | none |
| the two `raw-window-handle` supertraits | an `ANativeWindow` is expressible; `rwh` has an `AndroidNdkWindowHandle` | none |

## The four members that are missing

Named, because the point of the exercise is a list a port can start from:

1. **A deferred open.** `Host::open` is asked once, and a refusal ends the process. Android's honest
   first answer is "not yet". Either `open` gains a "pending" answer distinct from a refusal, or the
   loop retries the main window on a `HostEvent::Ready`-like event that the OS can send more than
   once. The second is smaller and matches the platform: the event already exists, it is `open_primary`
   that treats it as once-per-run.
2. **A pause.** The inverse of `Resumed`: stop drawing, keep the window set, keep every engine and its
   hook state. Today the only ways a window goes away are `close` (drops everything) and `exit`
   (ends the run).
3. **A revocable surface that is not a closed window.** `Gone` conflates "the user closed this" with
   "the OS withdrew this". They want different answers: the first drops the slot, the second keeps it
   and marks the surface missing. One more member, or `Gone { surface, kind }`.
4. **Insets.** Content the UI must stay inside, in logical px, per-surface, that changes without a
   resize (a keyboard appears, a status bar hides). This is `Surface::insets()` rather than a new
   event: it is a fact about the surface the loop already owns, it changes outside the loop's control,
   and the frame that reads it is the frame that draws around it.

## The one that is not about Android

The input vocabulary is `winit::event::WindowEvent`. Every host that is not winit — the layer shell in
`riode-platform-wayland`, and Android after it — must depend on winit to describe a pointer move. That
is the seam leaking one layer below where it claims to stop, and it is the item to settle **before**
the layer-shell host is rewritten over the seam, because that rewrite is the first proof and it would
otherwise be a proof that does not hold for the next host.

The vocabulary a host actually has to produce, read off `window_input.rs` and `pointer.rs`, is small:
pointer moved, pointer button, pointer left, wheel, modifiers, key, IME, focus, and the file drag.
That is ten variants of our own, and `winit_host.rs` would translate into them — the same shape the
surface seam already has, one layer down.
