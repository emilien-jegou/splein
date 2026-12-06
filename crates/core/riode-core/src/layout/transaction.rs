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
//!   unwinds cannot leave gliding switched off for the rest of the process.

use std::cell::Cell;

thread_local! {
    /// Open windows, by depth.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Whether the next layout pass must seed nothing.
    ///
    /// Armed when the *outermost* window closes, because the layout pass that consumes these writes
    /// runs after it — the frame's layout is a later step than the handler that wrote the signals.
    /// Read once per placed box and cleared once per layout pass.
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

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
    _private: (),
}

impl Window {
    fn open() -> Self {
        DEPTH.with(|depth| depth.set(depth.get() + 1));
        // Armed on the way *in* as well as on the way out: a layout pass that
        // somehow runs while the window is open is inside the transaction, and a
        // move seeded there must land too.
        PENDING.with(|pending| pending.set(true));
        Self { _private: () }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let still_open = DEPTH.with(|depth| {
            let still_open = depth.get().saturating_sub(1);
            depth.set(still_open);
            still_open
        });
        if still_open == 0 {
            PENDING.with(|pending| pending.set(true));
        }
    }
}

/// Whether the layout pass that is about to run must land its boxes instead of gliding them.
pub(crate) fn seeds_nothing() -> bool {
    PENDING.with(Cell::get)
}

/// Closes the window for the pass that just ran.
///
/// Called by the frame after layout: one pass consumes one window, so the frame after a transaction
/// glides again.
pub(crate) fn end_layout_pass() {
    PENDING.with(|pending| pending.set(false));
}

#[cfg(test)]
#[path = "transaction_tests.rs"]
mod tests;
