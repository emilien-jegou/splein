// Responsibility: Clocks — real and manual — for the write-behind debounce.

// The store used to define its own pair, and the second copy drifted: one used
// `checked_add` and the other `+`. One clock crate now, re-exported, so a test
// that drives the debouncer by hand and a toolkit that drives a TTL by hand are
// the same clock.
pub use riode_toolkit_common::{Clock, ManualClock, SystemClock};

use std::time::{Duration, Instant};

/// The default quiet window after the last enqueue before a key is due.
pub const DEFAULT_WINDOW: Duration = Duration::from_millis(40);

/// The default hard cap on how long churn can hold a key back, matching the
/// flush tick this coalescer replaces.
pub const DEFAULT_MAX_DELAY: Duration = Duration::from_millis(250);

/// Whether a key is due: quiet for `window` since its last enqueue, or held
/// since its first enqueue for `max_delay` (the churn escape hatch).
///
/// `first` is when the key was first enqueued and not yet flushed; `last` is
/// its most recent enqueue — [`crate::write::WriteBehind`] records both.
#[bon::builder]
pub fn is_due(first: Instant, last: Instant, now: Instant, window: Duration) -> bool {
    let quiet = now.duration_since(last) >= window;
    let aged = now.duration_since(first) >= DEFAULT_MAX_DELAY.max(window);
    quiet || aged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manual_clock_stands_still_until_advanced() {
        let start = Instant::now();
        let clock = ManualClock::new(start);
        assert_eq!(clock.now(), start);
        clock.advance(Duration::from_secs(1));
        assert_eq!(clock.now(), start + Duration::from_secs(1));
    }

    #[test]
    fn a_key_is_due_after_the_window_or_at_max_delay_despite_churn() {
        let start = Instant::now();
        let first = start;
        let last = start + Duration::from_millis(10);
        // Quiet past the window: due, whatever the age.
        assert!(is_due()
            .first(first)
            .last(last)
            .now(last + DEFAULT_WINDOW)
            .window(DEFAULT_WINDOW)
            .call());
        // Still churning: not due before the window, but max_delay forces it.
        assert!(!is_due()
            .first(first)
            .last(last)
            .now(start + DEFAULT_WINDOW / 2)
            .window(DEFAULT_WINDOW)
            .call());
        assert!(is_due()
            .first(first)
            .last(last)
            .now(start + DEFAULT_MAX_DELAY)
            .window(DEFAULT_WINDOW)
            .call());
    }
}
