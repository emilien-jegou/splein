// Responsibility: Proves the entry's one flight — who may settle it, and what supersedes it.

use super::FlightState;
use std::rc::Rc;

/// A fresh entry-side flight, and the owner that starts runs on it.
fn flight() -> (FlightState, Rc<()>) {
    (FlightState::default(), Rc::new(()))
}

/// The gate for D5: `settle` asks the ticket, not a counter, so a run that was superseded cannot
/// publish even if it reaches its apply step afterwards.
#[test]
fn a_superseded_run_cannot_settle() {
    let (mut flight, owner) = flight();
    let (first, _token) = flight.start(Rc::clone(&owner));
    let (second, _token) = flight.start(Rc::clone(&owner));
    assert!(
        !flight.settle(&first),
        "the first run's ticket was voided by the second start"
    );
    assert!(flight.settle(&second), "the live run settles");
}

/// A reader that joined someone else's fetch may stop watching, but only the owner's cancel retires
/// the run — and once it has, the ticket it started with is dead.
#[test]
fn only_the_owner_retires_the_run() {
    let (mut flight, owner) = flight();
    let (ticket, _token) = flight.start(Rc::clone(&owner));
    let stranger = Rc::new(());
    assert!(!flight.cancel_owned_by(&stranger), "not the owner's flight");
    assert!(ticket.is_live(), "a stranger's cancel leaves the run alone");
    assert!(flight.cancel_owned_by(&owner), "the owner's cancel retires it");
    assert!(!ticket.is_live());
    assert!(!flight.settle(&ticket), "a retired run publishes nothing");
}

/// Settling clears the flight, so a second `settle` on the same ticket is a no-op rather than a
/// second publish, and the next `start` is a fresh run.
#[test]
fn settling_clears_the_flight_and_the_next_start_is_live() {
    let (mut flight, owner) = flight();
    let (ticket, _token) = flight.start(Rc::clone(&owner));
    assert!(flight.settle(&ticket));
    assert!(!flight.settle(&ticket), "nothing left to settle");
    let (next, _token) = flight.start(Rc::clone(&owner));
    assert!(next.is_live());
    assert!(flight.settle(&next));
}
