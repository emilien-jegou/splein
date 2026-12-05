// Responsibility: `Signal::watch` coverage — change-only firing and dependency isolation.

use super::ambient_guard;
use super::signal::Signal;
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn watch_fires_on_change_and_not_on_subscribe() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let x = Signal::new(Rc::clone(&runtime), 0.0f32);

    let seen = Rc::new(RefCell::new(Vec::<f32>::new()));
    let sink = Rc::clone(&seen);
    x.watch(move |v| sink.borrow_mut().push(*v));

    // Subscribing alone must not deliver the current value: a motion event,
    // not an effect replay.
    assert_eq!(seen.borrow().len(), 0);

    x.set(50.0);
    assert_eq!(*seen.borrow(), vec![50.0]);
    // Every write fires — including one of an equal value, matching `set`'s
    // semantics; callers that want dedup use `set_if_changed`.
    x.set(50.0);
    x.set(75.0);
    assert_eq!(*seen.borrow(), vec![50.0, 50.0, 75.0]);
}

#[test]
fn watch_callback_reads_do_not_widen_the_dependency() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let x = Signal::new(Rc::clone(&runtime), 0.0f32);
    let other = Signal::new(Rc::clone(&runtime), String::from("a"));

    let seen = Rc::new(RefCell::new(0.0f32));
    let sink = Rc::clone(&seen);
    let other_for_callback = other;
    x.watch(move |v| {
        // Reading another signal inside the callback must not subscribe the
        // watch to it — the observer is popped before the callback runs.
        let _ = other_for_callback.get();
        *sink.borrow_mut() = *v;
    });

    x.set(1.0);
    assert_eq!(*seen.borrow(), 1.0);
    other.set(String::from("b"));
    // The watch did not fire for `other`'s write.
    assert_eq!(*seen.borrow(), 1.0);
}

#[test]
fn a_disposed_watch_stops_receiving_writes() {
    // The handle is the only way to stop a subscription registered outside a build:
    // no rebuild sweeps it, so without `dispose` the callback outlives its owner.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let x = Signal::new(Rc::clone(&runtime), 0.0f32);

    let seen = Rc::new(RefCell::new(Vec::<f32>::new()));
    let sink = Rc::clone(&seen);
    let mut watch = x.watch(move |v| sink.borrow_mut().push(*v));

    x.set(1.0);
    watch.dispose();
    x.set(2.0);
    assert_eq!(*seen.borrow(), vec![1.0], "a disposed watch hears nothing");
}

#[test]
fn dropping_the_handle_does_not_unhook_a_build_scoped_watch() {
    // Dropping is not disposal on purpose: most watches are made inside a build and
    // live as long as it, and unhooking them at the end of the registering statement
    // would silently kill a subscription the author expected to persist.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let x = Signal::new(Rc::clone(&runtime), 0.0f32);

    let seen = Rc::new(RefCell::new(0usize));
    let sink = Rc::clone(&seen);
    drop(x.watch(move |_| *sink.borrow_mut() += 1));

    x.set(1.0);
    assert_eq!(*seen.borrow(), 1, "the subscription outlives its handle");
}
