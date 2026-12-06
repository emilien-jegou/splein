// Responsibility: Hermetic tests for the sleep-inhibitor path — no bus, no thread.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{executor_of, pump_all, set_executor, Executor};
use riode_toolkit_system::{InhibitRequest, InhibitWhat, Logind};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;

#[test]
fn taking_an_inhibitor_returns_before_the_bus_call_completes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    // One worker, one queue slot. Gate the worker and fill the slot, so every
    // question after that is refused — which is a synchronous answer, and the
    // point of the test: the caller never waits for a bus, whatever the pool is
    // doing, and no bus is touched here at all.
    set_executor(&runtime, Executor::new(1, 1));
    let executor = executor_of(&runtime);
    let (release, gated) = mpsc::channel::<()>();
    let (started, running) = mpsc::channel::<()>();
    executor
        .submit(move || {
            started.send(()).ok();
            gated.recv().ok();
        })
        .expect("the worker takes the gate");
    running.recv().expect("the worker is gated");
    executor.submit(|| {}).expect("the one queue slot");
    let busy = executor.handle().pending();

    let logind = Logind::new(Rc::clone(&runtime));
    let held = logind.inhibit(InhibitRequest::new(
        InhibitWhat::IDLE_ONLY,
        "riode-test",
        "the test asks",
    ));

    assert!(
        held.get().is_none(),
        "an inhibitor is never reported before logind answers"
    );
    assert_eq!(
        executor.handle().pending(),
        busy,
        "an unanswered question must not queue a second job behind a full pool"
    );
    pump_all(&runtime);
    assert!(
        held.get().is_none(),
        "pumping cannot invent an answer"
    );
    release.send(()).ok();
}

#[test]
fn an_inhibitor_request_holds_every_bit_it_was_given() {
    let request = InhibitRequest::new(
        InhibitWhat::SLEEP_AND_SHUTDOWN,
        "riode-test",
        "the test asks",
    );
    assert_eq!(request.what(), InhibitWhat::SLEEP_AND_SHUTDOWN);
    assert_eq!(
        InhibitRequest::new(InhibitWhat::NONE, "nobody", "nothing").what(),
        InhibitWhat::NONE,
        "a request that blocks nothing holds nothing"
    );
}
