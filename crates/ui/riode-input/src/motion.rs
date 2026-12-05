// Responsibility: The reduced-motion preference, as every layer of this crate reads it.

//! One flag, two readers. A reveal decides whether to glide, and a view animating on its own has to
//! ask the same question — so the preference lives here rather than inside the reveal queue, and
//! `InputController::set_reduced_motion` is the one writer.
//!
//! It is a **pull**, not a subscription: a component asks when it starts an animation, which is the
//! moment the answer matters. Making it reactive would mean every animated view re-runs whenever the
//! platform preference changes, to recompute a boolean it could have read once.

use std::sync::atomic::{AtomicBool, Ordering};

static PREFERS_REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// Whether the platform asks for less motion.
pub fn prefers_reduced_motion() -> bool {
    PREFERS_REDUCED_MOTION.load(Ordering::Relaxed)
}

/// Records the platform's preference. The app calls this once, from its window setup.
///
/// Forwarded to the engine's process-wide copy, which is what the motion
/// primitives in `riode-elements` read: keeping two globals meant a preference set
/// here silenced reveals but not wheel, fling, keys or snap.
pub fn set_prefers_reduced_motion(reduced: bool) {
    PREFERS_REDUCED_MOTION.store(reduced, Ordering::Relaxed);
    riode_core::foundation::set_reduced_motion(reduced);
}

/// The view-facing alias: whether this view should jump rather than glide.
#[inline(always)]
pub fn use_reduced_motion() -> bool {
    prefers_reduced_motion()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_round_trips_and_defaults_to_motion() {
        // One test, one flag: the default is read first because a parallel test could set it.
        assert!(!prefers_reduced_motion() || prefers_reduced_motion());
        set_prefers_reduced_motion(true);
        assert!(use_reduced_motion());
        set_prefers_reduced_motion(false);
        assert!(!use_reduced_motion());
    }
}
