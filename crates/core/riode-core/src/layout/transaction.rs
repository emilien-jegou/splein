// Responsibility: A layout write that must land without gliding — the transaction window, and the
// flag the layout pass reads to seed nothing.

//! `layout::transaction(|| …)` says one thing: **the layout changes these writes cause are one
//! landing, and nothing they moved glides into place.**
//!
//! It exists because the builtin FLIP gave every moved box a glide, and there are moments a box must
//! jump: a gesture owns the box and its follower must not lag behind the pointer, a mode switch
//! rearranges a screen that should not appear to animate, a resize re-arranges three props that are
//! one decision. The first sketch for the gesture case was a pair of hooks —
//! `use_instant_layout(&r)` with `begin()`/`end()` — and the shape was wrong for a reason worth
//! naming: **none of that state belongs to an element.** It is one engine-wide window, so it is a
//! function taking a closure, and a closure cannot be left open by an early return or a `?`.
//!
//! The writes inside the window do not need the window to coalesce them: the engine lays out once
//! per frame, so everything written before the next frame is already one layout. What the window
//! decides is that *that* layout is an arrival rather than an arrangement change.
//!
//! Two consequences of the closure form, both deliberate:
//!
//! - **Nesting is one window.** The depth counter is what makes an inner window that closes while an
//!   outer one is still open *not* re-enable gliding halfway through.
//! - **A panic still closes it.** The window is a `Drop` guard, not a paired `end()`, so a body that
//!   unwinds cannot leave gliding switched off.
//!
//! The window belongs to the **session**, not to the thread. It used to be thread-local, so two
//! windows on one thread shared one depth and one pending flag: whether a box landed or glided then
//! depended on which engine laid out first, and one engine's transaction changed another engine's
//! frame. It now lives on the reactive runtime, which is the session handle a handler can reach; the
//! frame is where it is handed to the tree, because the frame holds both.
//!
//! A transaction outside any session arms nothing: there is no layout to suppress until an engine
//! exists, which is exactly when a body that writes signals before the first frame runs.

use super::super::reactive::ambient;

/// Runs `f` as one layout transaction: the layout changes it makes land at once, and nothing they
/// moved glides.
///
/// ```ignore
/// layout::transaction(|| {
///     width.set(320.0);
///     height.set(180.0);
/// });
/// ```
///
/// The next layout pass lands every box it moves — inside the window or not — because a frame lays
/// out once. That is the honest scope: the transaction covers the frame it opened in.
pub fn transaction<R>(f: impl FnOnce() -> R) -> R {
    let window = Window::open();
    let output = f();
    drop(window);
    output
}

/// One open window. Closes on drop, so a panic closes it too.
struct Window {
    session: Option<std::rc::Rc<std::cell::RefCell<crate::reactive::ReactiveRuntime>>>,
}

impl Window {
    fn open() -> Self {
        let session = ambient::current_runtime();
        if let Some(runtime) = &session {
            runtime.borrow_mut().open_landing_window();
        }
        Self { session }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(runtime) = self.session.take() {
            runtime.borrow_mut().close_landing_window();
        }
    }
}

#[cfg(test)]
#[path = "transaction_tests.rs"]
mod tests;
