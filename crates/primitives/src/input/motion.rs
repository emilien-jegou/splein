// Responsibility: The reduced-motion preference, as every layer of this crate reads it.

//! One flag, one writer.
//!
//! The value is the engine's (`riode_core::foundation::reduced_motion`), not a copy kept here. The
//! two used to keep separate globals, so a preference set through one reached half the animations:
//! reveals jumped while wheel, fling, keys and snap still glided.
//!
//! [`InputController::set_reduced_motion`](super::InputController::set_reduced_motion) is that
//! writer. It sets its own reveal queue **and** publishes to the engine, because a motion primitive
//! in `riode-primitives` is built from props, before any controller handle exists — the engine's copy
//! is the only thing such a value can consult. There is deliberately no free setter: a second way to
//! write this flag is a second truth. The controller's half stays per-runtime, so two windows and
//! two tests can disagree about what their own reveals do.
//!
//! It is a **pull**, not a subscription: a component asks when it starts an animation, which is the
//! moment the answer matters. Making it reactive would mean every animated view re-runs whenever
//! the platform preference changes, to recompute a boolean it could have read once.

/// Whether the platform asks for less motion.
pub fn prefers_reduced_motion() -> bool {
    riode_core::foundation::reduced_motion()
}

/// The view-facing alias: whether this view should jump rather than glide.
///
/// Named for the call site it sits beside, not for a slot it takes: it reads a value, it registers
/// nothing, so it is safe to call in a branch.
#[inline(always)]
pub fn use_reduced_motion() -> bool {
    prefers_reduced_motion()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_readers_are_the_engines_one_value() {
        // Read-only on purpose: writing this flag is the controller's job, and a test that wrote it
        // would be visible to every other test in the process.
        assert_eq!(use_reduced_motion(), prefers_reduced_motion());
        assert_eq!(prefers_reduced_motion(), riode_core::foundation::reduced_motion());
    }
}
