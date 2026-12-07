// Responsibility: The one-shot ticket a run must still hold to publish its outcome.

//! Two domains in this crate family have the same shape of race: a run is started, it may be
//! superseded or abandoned before it finishes, and its callback must then publish nothing. The
//! question the callback asks is never "which run am I" — it is "am I still the one".
//!
//! A generation counter answers that badly: every writer has to remember to bump it, and the bump is
//! prose. `query` learned this the hard way, twice — `reset` forgot to bump, so the run it was hiding
//! published `Success` over the `Idle` a frame later (the mutation path, 2026-12-09), and the flight
//! path still keeps a `run: u64` that a reader compares by number. This is the one token both paths
//! hold instead: the slot owns the live ticket, `cancel`/`reset` retire a run by voiding it, and a
//! body already past its token check has nothing left to write with.

use std::cell::Cell;
use std::rc::Rc;

/// One run's right to publish its outcome.
///
/// Cloned into the run's callback; the slot it was taken from keeps the live copy, which is the copy
/// that gets voided. Retiring a run and publishing its result happen in the same thread, so the
/// ticket is `Rc`-shared rather than atomic — the callback runs on the UI thread, never on the worker.
#[derive(Clone, Debug)]
pub struct ApplyTicket {
    /// Whether this run may still publish.
    alive: Rc<Cell<bool>>,
}

impl ApplyTicket {
    /// A fresh ticket, live from the moment it is made.
    #[must_use]
    pub fn new() -> Self {
        Self {
            alive: Rc::new(Cell::new(true)),
        }
    }

    /// Whether this run may still publish.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.alive.get()
    }

    /// Retires the run, for good. Idempotent: a second void changes nothing.
    pub fn void(&self) {
        self.alive.set(false);
    }
}

impl Default for ApplyTicket {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::ApplyTicket;

    #[test]
    fn a_ticket_is_live_until_it_is_voided() {
        let slot = ApplyTicket::new();
        let run = slot.clone();
        assert!(run.is_live());
        slot.void();
        assert!(!run.is_live(), "voiding the slot retires the run holding a clone");
        slot.void();
        assert!(!run.is_live(), "voiding twice is not a second state");
    }

    #[test]
    fn a_ticket_that_was_never_the_slot_stays_live() {
        // Two runs, one slot: only the ticket the slot holds can be retired, so a superseded run
        // that was already voided cannot come back to life when the next one starts.
        let first = ApplyTicket::new();
        let second = ApplyTicket::new();
        first.void();
        assert!(!first.is_live());
        assert!(second.is_live(), "a new run starts live");
    }
}
