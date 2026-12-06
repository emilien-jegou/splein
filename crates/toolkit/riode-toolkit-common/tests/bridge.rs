// Responsibility: Hermetic tests for the toolkit bridge — no engine, the test pumps.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::bridge::Bridge;
use std::cell::RefCell;
use std::rc::Rc;

fn runtime() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

#[test]
fn events_apply_in_order_on_pump() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    bridge.on_event(move |event| sink.borrow_mut().push(*event));

    sender.emit(1);
    sender.emit(2);
    sender.emit(3);
    assert_eq!(bridge.pump(), 3);
    assert_eq!(*seen.borrow(), vec![1, 2, 3]);
    assert!(!bridge.has_pending());
}

#[test]
fn handlers_may_capture_signals() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    let total = riode_core::reactive::Signal::new(_runtime.clone(), 0u32);
    bridge.on_event(move |event| total.set(total.get() + *event));

    sender.emit(10);
    sender.emit(20);
    bridge.pump();
    assert_eq!(total.get(), 30);
}

#[test]
fn panicking_handler_does_not_kill_the_pump() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    let seen = Rc::new(RefCell::new(Vec::new()));

    bridge.on_event(|event| {
        if *event == 2 {
            panic!("handler bug");
        }
    });
    let sink = Rc::clone(&seen);
    bridge.on_event(move |event| sink.borrow_mut().push(*event));

    sender.emit(1);
    sender.emit(2);
    sender.emit(3);
    assert_eq!(bridge.pump(), 3);
    assert_eq!(*seen.borrow(), vec![1, 2, 3]);
}

#[test]
fn off_event_stops_delivery() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let id = bridge.on_event(move |event| sink.borrow_mut().push(*event));

    sender.emit(1);
    bridge.pump();
    bridge.off_event(id);
    sender.emit(2);
    bridge.pump();
    assert_eq!(*seen.borrow(), vec![1]);
}

#[test]
fn emitting_after_close_does_not_panic() {
    let (bridge, sender) = Bridge::<u32>::channel();
    drop(bridge);
    sender.emit(1); // the shell is gone; the event drops silently
}

#[test]
fn pump_is_bounded_so_a_flooding_backend_yields() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    for event in 0..10_000 {
        sender.emit(event);
    }
    let applied = bridge.pump();
    assert_eq!(applied, 256);
    assert!(bridge.has_pending());
    let applied = bridge.pump();
    assert_eq!(applied, 256);
}

#[test]
fn has_pending_agrees_with_the_queue_after_a_flood() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    for event in 0..10_000 {
        sender.emit(event);
    }
    assert!(bridge.has_pending(), "ten thousand queued events are pending work");
    // The queue is the length, so draining it is the whole answer — there is no
    // tally that a missed decrement could leave stuck at one.
    while bridge.pump() > 0 {}
    assert!(
        !bridge.has_pending(),
        "a drained queue never reports work forever"
    );
}

#[test]
fn a_concurrent_emit_and_pump_never_reports_pending_when_empty() {
    let (_runtime, _guard) = runtime();
    let (bridge, sender) = Bridge::<u32>::channel();
    let seen = Rc::new(std::cell::Cell::new(0u32));
    let counter = Rc::clone(&seen);
    bridge.on_event(move |_| counter.set(counter.get() + 1));

    // The interleaving that broke the old tally: the pump dequeues while the
    // emitter is still raising its count, so a `usize` written by one side and
    // read by the other ends up one off and never right again.
    let emitter = sender.clone();
    let handle = std::thread::spawn(move || {
        for value in 0..2_000u32 {
            emitter.emit(value);
        }
    });
    for _ in 0..400 {
        bridge.pump();
        std::thread::yield_now();
    }
    handle.join().expect("the emitter finished");
    while bridge.pump() > 0 {}

    assert!(
        !bridge.has_pending(),
        "the queue is empty, so nothing is pending"
    );
    assert_eq!(
        seen.get(),
        2_000,
        "every event was delivered exactly once, across two threads"
    );
}
