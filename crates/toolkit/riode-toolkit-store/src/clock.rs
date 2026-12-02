// Responsibility: Clocks — real and manual — for the write-behind debounce.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Where time comes from. The coalescer in [`crate::write`] reads time only
/// through this trait, so tests can advance a [`ManualClock`] instead of
/// sleeping.
pub trait Clock {
    /// The current instant.
    fn now(&self) -> Instant;
}

/// The real clock: every [`Clock::now`] call reads the wall clock.
#[derive(Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A clock a test drives by hand: call [`ManualClock::advance`] to move time
/// forward and observe the debouncer's decisions without ever sleeping.
pub struct ManualClock {
    current: Cell<Instant>,
}

impl ManualClock {
    /// A manual clock anchored at `start`; time does not move until
    /// [`ManualClock::advance`] is called.
    pub fn at(start: Instant) -> Self {
        Self {
            current: Cell::new(start),
        }
    }

    /// Move the clock forward by `step`.
    pub fn advance(&self, step: Duration) {
        self.current.set(self.current.get() + step);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        self.current.get()
    }
}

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
        let clock = ManualClock::at(start);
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
        assert!(is_due(first, last, last + DEFAULT_WINDOW, DEFAULT_WINDOW));
        // Still churning: not due before the window, but max_delay forces it.
        assert!(!is_due(first, last, start + DEFAULT_WINDOW / 2, DEFAULT_WINDOW));
        assert!(is_due(
            first,
            last,
            start + DEFAULT_MAX_DELAY,
            DEFAULT_WINDOW
        ));
    }
}
