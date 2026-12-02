// Single responsibility: The engine-wide motion configuration — test mode flag.
//
// Test mode is per-test-binary and global by nature (test setup runs before
// any view mounts); consumers are the follower cells and phase runs. Kept to
// one flag with no pending/adoption machinery: the previous take-once model
// raced between parallel test runtimes, and test mode has exactly one honest
// consumer pattern — set it in setup, before creating the runtime under test.

use std::sync::atomic::{AtomicBool, Ordering};

static SKIP_ANIMATIONS: AtomicBool = AtomicBool::new(false);

/// Whether animated values must land instantly (test mode, or inside
/// [`instant`]'s scope).
pub fn skip_animations() -> bool {
    SKIP_ANIMATIONS.load(Ordering::Relaxed) || INSTANT_DEPTH.with(|depth| depth.get() > 0)
}

/// Turns test mode on or off. Set it in test setup, before the runtime that
/// must adopt it is created.
pub fn set_skip_animations(skip: bool) {
    SKIP_ANIMATIONS.store(skip, Ordering::Relaxed);
}

thread_local! {
    /// Scope depth of `instant` — nesting just counts.
    static INSTANT_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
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
