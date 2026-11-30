// Responsibility: Poll policy and observation counting for polling-backed hooks.
//
// `Poll` states the policy; the warden turns "someone is watching" into "the
// poll loop runs". A hook's poll loop runs while at least one observer holds a
// lease, and stops when the last one drops — so an unread hook costs nothing,
// the same rule `use_peaks` and `.animated(t)` live by.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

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
    observers: Rc<Cell<usize>>,
}

/// A live observation of a polling hook. Dropping it releases the lease.
pub struct PollLease {
    observers: Rc<Cell<usize>>,
}

impl PollWarden {
    /// Acquires one observation lease; the poll loop runs while any lease lives.
    pub fn lease(&self) -> PollLease {
        self.observers.set(self.observers.get() + 1);
        PollLease {
            observers: Rc::clone(&self.observers),
        }
    }

    /// Whether at least one observer holds a lease.
    pub fn observed(&self) -> bool {
        self.observers.get() > 0
    }
}

impl Drop for PollLease {
    fn drop(&mut self) {
        // The count cannot go negative: a lease exists only while its warden's
        // count includes it, and the warden outlives the lease by construction
        // (the lease holds a clone of the same `Rc<Cell>`).
        self.observers.set(self.observers.get().saturating_sub(1));
    }
}
