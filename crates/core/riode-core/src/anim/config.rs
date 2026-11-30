// Single responsibility: The engine-wide motion configuration — test mode flag.
//
// Test mode is per-test-binary and global by nature (test setup runs before
// any view mounts); consumers are the follower cells and phase runs. Kept to
// one flag with no pending/adoption machinery: the previous take-once model
// raced between parallel test runtimes, and test mode has exactly one honest
// consumer pattern — set it in setup, before creating the runtime under test.

use std::sync::atomic::{AtomicBool, Ordering};

static SKIP_ANIMATIONS: AtomicBool = AtomicBool::new(false);

/// Whether animated values must land instantly (test mode).
pub fn skip_animations() -> bool {
    SKIP_ANIMATIONS.load(Ordering::Relaxed)
}

/// Turns test mode on or off. Set it in test setup, before the runtime that
/// must adopt it is created.
pub fn set_skip_animations(skip: bool) {
    SKIP_ANIMATIONS.store(skip, Ordering::Relaxed);
}
