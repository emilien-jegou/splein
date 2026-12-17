// Responsibility: The one rule for when a flurry of file edits counts as finished.

//! # Why a quiet period, and why one of it
//!
//! A save is not one event. An editor truncates the file, writes it, may rename
//! a temporary over it, and a formatter writes again a moment later. Building on
//! the first event compiles a half-written file; the write that follows then
//! lands mid-build, and the loop pays for two compiles of source that only one
//! of which ever existed on disk for long.
//!
//! So an edit is acted on when the filesystem has been *quiet* for one period —
//! and the same period answers the second question: a build that newer edits
//! have made obsolete is cut, not finished. Cutting after the same quiet period
//! is what bounds the mechanism: a cut needs a full quiet period since the last
//! change, and a cut clears the change it was for, so two cuts can never be
//! closer together than the period itself.
//!
//! Ahead of a build and in the middle of one, "the developer stopped typing" is
//! one question with one answer; two comparisons would drift apart.

use std::time::{Duration, Instant};

/// How long the filesystem has to stay quiet before an edit is acted on.
///
/// One second, for the same reason as the freshness interval the supervisor
/// checks alongside it: any shorter and a formatter's second write arrives
/// mid-build, any longer and a save stops feeling like it did anything.
pub(super) const QUIET_PERIOD: Duration = Duration::from_secs(1);

/// Whether edits that last landed at `change_time` have had their quiet period.
///
/// `now` is passed in rather than read here so the rule is a pure comparison and
/// the tests can put a build in the middle of a flurry without sleeping.
pub(super) fn settled(change_time: Instant, now: Instant) -> bool {
    now.duration_since(change_time) >= QUIET_PERIOD
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(base: Instant, millis: u64) -> Instant {
        base + Duration::from_millis(millis)
    }

    #[test]
    fn a_flurry_is_not_settled_until_it_has_been_quiet_for_the_period() {
        let saved = Instant::now();
        assert!(!settled(saved, saved), "a save is not its own quiet period");
        assert!(!settled(saved, later(saved, 999)));
        assert!(
            settled(saved, later(saved, 1000)),
            "the period itself is enough: the boundary is inclusive"
        );
        assert!(settled(saved, later(saved, 30_000)));
    }

    #[test]
    fn the_period_is_the_second_the_console_promises() {
        assert_eq!(QUIET_PERIOD, Duration::from_secs(1));
    }
}
