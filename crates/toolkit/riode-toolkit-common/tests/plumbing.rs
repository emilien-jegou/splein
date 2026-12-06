// Responsibility: Hermetic tests for the availability head and the poll warden.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{executor_of, set_executor, Availability, Executor, Poll, PollWarden};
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

#[test]
fn an_injected_executor_runs_the_job_on_its_worker() {
    // What a daemon gets instead of `thread::spawn`: one queue with a cap, a
    // refusal it can report, and a worker a test can see.
    let (runtime, _guard) = runtime();
    set_executor(&runtime, Executor::new(1, 2));
    let slot = executor_of(&runtime);

    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    slot.submit(move || done_tx.send(()).expect("done channel open"))
        .expect("the queue takes one job");
    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the injected worker ran the job");
    assert_eq!(slot.handle().capacity(), 2, "the injected executor is the one read");
}
