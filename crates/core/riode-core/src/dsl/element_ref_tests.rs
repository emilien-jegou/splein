// Responsibility: Proof of the handle's event surface — a stream before mount, and an emit with nowhere to go.

use super::*;
use std::cell::RefCell;

fn handle() -> ElementRef {
    ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
}

#[derive(Clone)]
struct TaskEvent;

#[test]
fn a_stream_can_be_subscribed_before_the_element_exists() {
    // A component body runs once, before reconciliation, so this is the normal case rather than an
    // edge one: the subscription has to wait for the element instead of requiring it.
    let handle = handle();
    let stream = handle.subscribe::<TaskEvent>();
    assert_eq!(stream.count(), 0);
    assert!(stream.latest().is_none());
    assert!(!handle.is_bound());
}

#[test]
fn an_emit_from_an_unbound_handle_is_refused() {
    // Nowhere to emit from: dropping it is honest, where replaying it against wherever the handle
    // later lands would deliver an event from a place the caller never named.
    assert!(!handle().emit(TaskEvent));
}
