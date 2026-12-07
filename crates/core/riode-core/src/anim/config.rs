// Single responsibility: The engine-wide motion configuration — test mode flag.
//
// Test mode is read by the thread that mounts (the follower cells and phase runs adopt
// their transition there), so that thread is its scope — not the process. The flag used
// to be a process-global `AtomicBool`, which is exactly the design a parallel test binary
// breaks: one test sets it in setup, another test's runtime on another thread reads it
// mid-run and silently skips its animation. `instant` remains the scoped form for a body;
// this is the form for "everything this thread mounts from here on".
//
// Layout FLIP is here for the same reason (see `roadmap/animation-triggers.md`):
// whether a moved box glides is a *frame-pass* fact, read by the layout pass
// that measures the move. `MotionConfig` is a `Ctx` — a value a prop binds and
// the reactive layer reads later — so it cannot decide at build time what a
// layout pass does this frame. The engine-wide switch is the honest home until
// the policy has a readable form.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use super::spring::Spring;

static LAYOUT_MOTION: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Whether this thread's animations land instantly. Thread-local because the reader is
    /// the thread that mounts: see the module note on why the process is the wrong scope.
    static SKIP_ANIMATIONS: Cell<bool> = const { Cell::new(false) };
}

/// Whether animated values must land instantly (test mode, or inside
/// [`instant`]'s scope).
pub fn skip_animations() -> bool {
    SKIP_ANIMATIONS.with(Cell::get) || INSTANT_DEPTH.with(|depth| depth.get() > 0)
}

/// Turns test mode on or off for the calling thread. Set it in test setup, before the runtime
/// that must adopt it is created — and on the thread that creates that runtime, because the flag
/// does not cross threads.
pub fn set_skip_animations(skip: bool) {
    SKIP_ANIMATIONS.with(|flag| flag.set(skip));
}

/// Whether a box whose layout moved it glides into its new slot instead of
/// jumping there: the builtin FLIP.
///
/// Off by default, because turning it on changes how *every* box in the app
/// moves. The layout pass measures the move and seeds the offset; this flag is
/// the one engine-wide answer to "should that measurement animate". A single
/// box opts back out with `layout="none"`, and test mode
/// ([`skip_animations`]) suppresses it outright so a test's boxes land where
/// layout put them.
pub fn layout_motion() -> bool {
    LAYOUT_MOTION.load(Ordering::Relaxed) && !skip_animations()
}

/// Turns layout FLIP on or off engine-wide. Set it in setup, before the
/// runtime that must adopt it is created.
pub fn set_layout_motion(on: bool) {
    LAYOUT_MOTION.store(on, Ordering::Relaxed);
}

thread_local! {
    /// The spring a layout-driven move settles on.
    ///
    /// Thread-local rather than global because it is read once per moved box
    /// per layout frame — thousands of reads on a bushy tree — and a lock on
    /// that path would cost more than the animation. Set it from the thread
    /// that mounts; every thread that lays a tree out keeps its own.
    static LAYOUT_SPRING: Cell<Spring> = const { Cell::new(Spring::snappy()) };
}

/// The spring layout-driven moves settle on. Snappy by default: a box that
/// glides into place should not feel like it is being dragged there.
pub fn layout_spring() -> Spring {
    LAYOUT_SPRING.with(|spring| spring.get())
}

/// Replaces the spring layout-driven moves settle on. Boxes already in flight
/// keep the spring they started with.
pub fn set_layout_spring(spring: Spring) {
    LAYOUT_SPRING.with(|slot| slot.set(spring));
}

thread_local! {
    /// Scope depth of `instant` — nesting just counts.
    static INSTANT_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Runs `body` with every transition adopted inside committing instantly.
///
/// The scoped twin of [`skip_animations`]: a caller sets props inside
/// `instant(|| ...)` and the transition machinery decides "skip" for the
/// duration — the value lands this frame, no tween. Thread-local because the
/// adoption decision runs synchronously on the thread that writes the signal.
///
/// Nesting counts: only the outermost scope's exit restores animation.
pub fn instant<R>(body: impl FnOnce() -> R) -> R {
    INSTANT_DEPTH.with(|depth| depth.set(depth.get() + 1));
    let out = body();
    INSTANT_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    out
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;
