// Responsibility: Poll policy and observation counting for polling-backed hooks.
//
// `Poll` states the policy; the warden turns "someone is watching" into "the
// poll loop runs". A hook's poll loop runs while at least one observer holds a
// lease, and stops when the last one drops — so an unread hook costs nothing,
// the same rule `use_peaks` and `.animated(t)` live by.

use std::time::Duration;

use crate::counter::{Counter, Permit};

/// How often a polling-backed hook refreshes its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    /// Refresh on a fixed period. The floor is one millisecond; anything
    /// tighter is a busy loop and the warden clamps it.
    Every(Duration),
    /// Refresh only when an explicit command asks (pull hooks).
    OnDemand,
    /// Never refresh on a timer; the hook is fully event-driven.
    Never,
}

impl Poll {
    /// The refresh period, if any. Clamps sub-millisecond periods to one
    /// millisecond: tighter than that is a busy loop, not a poll.
    pub fn period(&self) -> Option<Duration> {
        let floor = Duration::from_millis(1);
        match self {
            Poll::Every(period) => Some((*period).max(floor)),
            Poll::OnDemand | Poll::Never => None,
        }
    }
}

/// Counts observers of a polling-backed hook.
///
/// The hook's poll loop runs while `observed()` is true; a backend thread
/// checks it between refreshes. Leases are RAII: dropping the last lease stops
/// the loop on its next lap.
#[derive(Clone, Default)]
pub struct PollWarden {
    observers: Counter,
}

/// A live observation of a polling hook. Dropping it releases the lease — the
/// permit owns the release, so it cannot happen twice or with nothing counted.
pub struct PollLease {
    _permit: Option<Permit>,
}

impl PollWarden {
    /// A warden whose ceiling a test can set.
    ///
    /// The real warden's ceiling is the machine's, so every lease succeeds; this
    /// exists to show that the limit is a refusal rather than a wrap. A lease
    /// taken past the ceiling is inert — it holds no permit, so its drop cannot
    /// release a unit someone else holds.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            observers: Counter::with_limit(limit),
        }
    }

    /// Acquires one observation lease; the poll loop runs while any lease lives.
    ///
    /// At the counter's ceiling the lease is inert rather than a wrap: the loop
    /// keeps running for the observers already counted, which is what the
    /// unrepresentable 2^64th observer should have done anyway.
    pub fn lease(&self) -> PollLease {
        PollLease {
            _permit: self.observers.acquire(),
        }
    }

    /// Whether at least one observer holds a lease.
    pub fn observed(&self) -> bool {
        self.observers.count() > 0
    }
}

