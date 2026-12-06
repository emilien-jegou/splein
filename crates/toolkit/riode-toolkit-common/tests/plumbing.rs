// Responsibility: Hermetic tests for the availability head and the poll warden.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{
    executor_of, set_executor, Availability, Executor, Poll, PollWarden, Subscription,
};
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

#[test]
fn a_waiter_returns_early_when_the_token_is_cancelled() {
    // A backend loop that sleeps in fixed steps keeps reading /proc after its
    // head is gone. The waiter is how the drop reaches it.
    let (cancel, canceller) = riode_toolkit_common::cancel::channel();
    let waiter = cancel.waiter();
    let started = std::time::Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        canceller.cancel();
    });
    assert!(waiter.wait(Duration::from_secs(30)), "the token was cancelled");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the wait returned on the cancellation, not on its timeout"
    );
}

#[test]
fn a_cancellable_lease_cancels_its_token_on_the_last_drop() {
    let (runtime, _guard) = runtime();
    let (lease, cancel) = Subscription::cancellable(&runtime, std::rc::Rc::new(|| 0));
    let clone = lease.clone();
    assert!(!cancel.is_cancelled(), "a live head has not cancelled anything");
    drop(clone);
    assert!(!cancel.is_cancelled(), "a dropped clone is not the end of the head");
    drop(lease);
    assert!(
        cancel.is_cancelled(),
        "the last lease ends the registration and the work behind it"
    );
}

#[test]
fn a_counter_at_its_limit_does_not_wrap() {
    use riode_toolkit_common::{instant_after, saturating_between, Counter};

    let counter = Counter::with_limit(2);
    let first = counter.acquire().expect("the first unit");
    let second = counter.acquire().expect("the second unit");
    assert_eq!(counter.count(), 2);
    assert!(
        counter.acquire().is_none(),
        "the ceiling is a refusal, not a wrap to zero"
    );
    drop(first);
    assert_eq!(counter.count(), 1, "a dropped permit releases its unit");
    drop(second);
    assert_eq!(counter.count(), 0);

    // A release with nothing acquired is the floor, not `usize::MAX`.
    counter.release_floored();
    assert_eq!(counter.count(), 0, "release is floored at zero");
    assert!(counter.increment(), "an unbounded-increment path still counts");
    assert_eq!(counter.count(), 1);

    // And the two arithmetic shapes the audit found: clamped, never panicking.
    let now = std::time::Instant::now();
    assert_eq!(
        instant_after(now, Duration::from_secs(1)),
        now + Duration::from_secs(1)
    );
    assert_eq!(
        instant_after(now, Duration::MAX),
        now,
        "an advance past the last representable reading keeps the one it had"
    );
    assert_eq!(saturating_between(5, 9), -4);
    assert_eq!(
        saturating_between(i64::MAX, 1),
        i64::MAX - 1,
        "no overflow, no panic"
    );
    assert_eq!(saturating_between(0, i64::MIN), i64::MAX);
}

#[test]
fn a_poll_lease_at_the_count_limit_never_wraps_to_unobserved() {
    let warden = PollWarden::with_limit(1);
    let held = warden.lease();
    assert!(warden.observed(), "one lease means observed");

    // Past the ceiling the lease is inert: it holds no permit, so it cannot make
    // the count wrap to zero (a debug panic, a release build's "nobody is
    // watching") and cannot release a unit it never took.
    let inert = warden.lease();
    drop(held);
    assert!(!warden.observed(), "the inert lease released nothing of its own");
    drop(inert);
    assert!(!warden.observed(), "and dropping it twice over is still nothing");

    // A fresh lease past the freed ceiling works again: the refusal is not sticky.
    let again = warden.lease();
    assert!(warden.observed());
    drop(again);
}
