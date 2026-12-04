// Responsibility: Proof that a subscription publishes what arrived and how many times, as signals.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A runtime and a stream on it. The `Rc` is returned because a `Signal` is a Copy handle that does
/// not keep its engine alive — the test owns the runtime for the length of the assertion.
fn stream() -> (Rc<RefCell<ReactiveRuntime>>, EventStream<TaskEvent>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let stream = EventStream::new(Rc::clone(&runtime));
    (runtime, stream)
}

#[derive(Clone, PartialEq, Debug)]
struct TaskEvent {
    name: &'static str,
}

#[test]
fn a_fresh_stream_has_seen_nothing() {
    let (_rt, stream) = stream();
    assert!(stream.latest().is_none());
    assert_eq!(stream.count(), 0);
}

#[test]
fn a_push_publishes_the_payload_and_the_count() {
    let (_rt, stream) = stream();
    stream.push(&TaskEvent { name: "first" });
    stream.push(&TaskEvent { name: "second" });

    assert_eq!(stream.count(), 2);
    assert_eq!(
        stream.latest().as_deref().map(|e| e.name),
        Some("second"),
        "latest is the most recent, not the first"
    );
}

#[test]
fn the_same_payload_twice_still_counts_twice() {
    // The reason `count` exists: two identical events are two events, and a stream bound to
    // `latest` alone would have no way to say so.
    let (_rt, stream) = stream();
    let once = TaskEvent { name: "same" };
    stream.push(&once);
    stream.push(&once);

    assert_eq!(stream.count(), 2);
}

#[test]
fn a_callback_runs_once_per_event() {
    let (_rt, stream) = stream();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    stream.on(move |event: &TaskEvent| sink.borrow_mut().push(event.name));

    stream.push(&TaskEvent { name: "a" });
    stream.push(&TaskEvent { name: "b" });

    assert_eq!(*seen.borrow(), vec!["a", "b"]);
}
