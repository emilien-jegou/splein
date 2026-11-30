// Responsibility: Hermetic tests for the availability head and the poll warden.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{Availability, Poll, PollWarden};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

fn runtime() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

#[test]
fn availability_starts_unavailable_and_not_ready() {
    let (runtime, _guard) = runtime();
    let head = Availability::new(runtime);
    assert!(!head.available().get());
    assert!(!head.ready().get());
}

#[test]
fn degraded_head_is_inert_by_construction() {
    let (runtime, _guard) = runtime();
    let head = Availability::degraded(runtime);
    assert!(!head.available().get());
    assert!(!head.ready().get());
}

#[test]
fn availability_transitions_are_visible_through_the_signals() {
    let (runtime, _guard) = runtime();
    let head = Availability::new(runtime);
    head.set_available(true);
    head.set_ready(true);
    assert!(head.available().get());
    assert!(head.ready().get());

    // A daemon name lost reverts availability; ready reverts with the wipe.
    head.set_available(false);
    head.set_ready(false);
    assert!(!head.available().get());
    assert!(!head.ready().get());
}

#[test]
fn poll_period_is_clamped_to_a_millisecond_floor() {
    assert_eq!(Poll::Every(Duration::from_secs(2)).period(), Some(Duration::from_secs(2)));
    assert_eq!(Poll::Every(Duration::from_micros(50)).period(), Some(Duration::from_millis(1)));
    assert_eq!(Poll::OnDemand.period(), None);
    assert_eq!(Poll::Never.period(), None);
}

#[test]
fn warden_runs_the_loop_only_while_observed() {
    let warden = PollWarden::default();
    assert!(!warden.observed());

    let lease = warden.lease();
    assert!(warden.observed());

    let second = warden.lease();
    drop(lease);
    assert!(warden.observed(), "the second lease keeps the loop running");

    drop(second);
    assert!(!warden.observed(), "the last lease drop stops the loop");
}
