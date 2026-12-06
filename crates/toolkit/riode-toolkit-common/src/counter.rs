// Responsibility: A count that cannot wrap, and the arithmetic that must not panic.

// Four sites hand-rolled the same tally: a `usize` incremented on one path and
// decremented on another, with the decrement trusting the increment. Two of them
// could go below zero, and `usize - 1` at zero panics in debug and wraps in
// release — one answer is a crash, the other is a count of 18 quintillion
// observers. The tally is not the point: what is missing is that acquisition is
// checked and release is owned by the thing that acquired, so a release cannot
// run twice and cannot run on nothing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A count with a ceiling and a floor.
///
/// `Clone` is another handle on the same count. Acquisition is checked — the
/// ceiling is a refusal, not a wrap — and release is floored at zero, so an
/// unbalanced caller reads as empty instead of as the machine's largest number.
#[derive(Clone)]
pub struct Counter {
    state: Arc<State>,
}

struct State {
    count: AtomicUsize,
    limit: usize,
}

/// One acquired unit of a [`Counter`]. Dropping it releases the unit exactly
/// once, which is why a caller cannot release twice or forget to release.
pub struct Permit {
    state: Arc<State>,
}

impl Counter {
    /// A counter whose only ceiling is the machine's.
    pub fn new() -> Self {
        Self::with_limit(usize::MAX)
    }

    /// A counter that refuses acquisition after `limit` units.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            state: Arc::new(State {
                count: AtomicUsize::new(0),
                limit,
            }),
        }
    }

    /// Takes one unit, or `None` at the ceiling.
    pub fn acquire(&self) -> Option<Permit> {
        let acquired = self.state.count.try_update(
            Ordering::AcqRel,
            Ordering::Acquire,
            |count| (count < self.state.limit).then_some(count + 1),
        );
        match acquired {
            Ok(_) => Some(Permit {
                state: Arc::clone(&self.state),
            }),
            Err(_) => None,
        }
    }

    /// Takes one unit without a permit, for a count its releaser does not hold —
    /// a queue depth an emitter raises and a pump lowers. `false` at the ceiling.
    pub fn increment(&self) -> bool {
        self.state
            .count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < self.state.limit).then_some(count + 1)
            })
            .is_ok()
    }

    /// Releases one unit, floored at zero.
    ///
    /// The floor is the whole point: a release that runs with nothing acquired
    /// leaves the count at zero, where a bare `usize - 1` would panic in debug
    /// and wrap in release.
    pub fn release_floored(&self) {
        let released = self.state.count.try_update(
            Ordering::AcqRel,
            Ordering::Acquire,
            |count| count.checked_sub(1),
        );
        if released.is_err() {
            tracing::debug!(target: "riode::toolkit", "counter released with nothing acquired");
        }
    }

    /// The current count.
    pub fn count(&self) -> usize {
        self.state.count.load(Ordering::Acquire)
    }

    /// The ceiling this counter refuses past.
    pub fn limit(&self) -> usize {
        self.state.limit
    }
}

impl Default for Counter {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        // A permit exists only because a unit was taken, and it is dropped once:
        // a plain decrement cannot underflow here.
        self.state.count.fetch_sub(1, Ordering::AcqRel);
    }
}

/// `then + by`, and an addition whose result `Instant` cannot represent keeps
/// `then` rather than panicking.
///
/// A clock is not worth crashing a shell over: the reading it already had is a
/// truthful answer, and a wrapped one is not.
pub fn instant_after(then: Instant, by: Duration) -> Instant {
    then.checked_add(by).unwrap_or(then)
}

/// `now - then` for Unix seconds, clamped instead of panicking.
///
/// A timestamp from the future, or a clock that jumped, is a very long while —
/// not a reason for a relative-time formatter to abort the frame.
pub fn saturating_between(now: i64, then: i64) -> i64 {
    now.saturating_sub(then)
}
