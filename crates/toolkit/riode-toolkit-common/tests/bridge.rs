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
