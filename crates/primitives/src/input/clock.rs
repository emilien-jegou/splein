// Responsibility: The clock a key dispatcher reads, so sequence expiry is a deadline a test states
// rather than a countdown a frame loop feeds.

//! A two-chord sequence expires unless its second chord arrives in time, and which presses resolve
//! therefore depends on the clock. The dispatcher used to keep that clock itself: a `now_ms` float
//! the client advanced from the frame loop with `tick(dt)`, accumulating `.max(0.0)`-clamped
//! deltas, and an `expires_at` that only the accumulation could reach. Two consequences, both bad:
//! timing could not be tested without driving frames, and a dispatcher nobody ticked never expired
//! a prefix at all — the honest degradation for a headless test was also the behaviour of a client
//! that forgot to call it.
//!
//! This trait is the seam. [`SystemClock`] is what a controller uses; [`ManualClock`] is what a
//! test hands to [`KeyDispatcher::with_clock`](super::KeyDispatcher::with_clock) so "the window
//! elapsed" is one `advance` call and never a sleep.

use std::cell::Cell;
use std::time::Instant;

/// A monotonic millisecond clock.
pub trait Clock {
    /// Milliseconds since an arbitrary origin. Only differences are meaningful.
    fn now_ms(&self) -> f64;
}

/// The process's own monotonic time — what a running shell uses.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> f64 {
        use std::sync::OnceLock;
        // One origin per process: `Instant` has no epoch of its own, and a per-call origin would
        // make every reading zero.
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

/// A clock a test drives by hand.
#[derive(Debug, Default)]
pub struct ManualClock {
    now_ms: Cell<f64>,
}

impl ManualClock {
    /// A clock reading zero, waiting to be advanced.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves time forward by `dt_ms`.
    ///
    /// No clamp, deliberately: a test that moves time backwards gets a clock that went backwards,
    /// which is a bug in the test rather than something this type should quietly correct.
    pub fn advance(&self, dt_ms: f64) {
        self.now_ms.set(self.now_ms.get() + dt_ms);
    }

    /// Puts the clock at an absolute reading.
    pub fn set(&self, now_ms: f64) {
        self.now_ms.set(now_ms);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> f64 {
        self.now_ms.get()
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, ManualClock, SystemClock};

    #[test]
    fn a_manual_clock_reads_what_it_was_advanced_to() {
        let clock = ManualClock::new();
        assert_eq!(clock.now_ms(), 0.0);
        clock.advance(400.0);
        assert_eq!(clock.now_ms(), 400.0);
        clock.set(12.0);
        assert_eq!(clock.now_ms(), 12.0);
    }

    #[test]
    fn the_system_clock_only_moves_forward() {
        let clock = SystemClock;
        let first = clock.now_ms();
        let second = clock.now_ms();
        assert!(second >= first, "{second} < {first}");
    }
}
