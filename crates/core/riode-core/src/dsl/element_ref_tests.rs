// Responsibility: Proof of the handle's surface — events before mount, and the geometry a bound box
// publishes.

use super::super::imports::{ambient_guard, use_memo, Cx};
use super::*;
use crate::foundation::snapshot::MeasuredElement;
use crate::foundation::{Point, ResolvedRect};
use crate::tree::{NodeId, TreeArena};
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

/// A rect whose every edge, midpoint and corner is a different number, so a wrong read cannot pass
/// by coincidence.
const BOX: ResolvedRect = ResolvedRect {
    x: 10.0,
    y: 20.0,
    width: 100.0,
    height: 40.0,
};

/// A handle bound to a node this frame's snapshot reports as `BOX`, plus the runtime that owns the
/// table so a test can measure the same box differently on the next frame.
fn bound() -> (ElementRef, Rc<RefCell<ReactiveRuntime>>, u64) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = ElementRef::new(Rc::clone(&runtime));
    let node = NodeId::new(9, 1);
    handle.bind(&TreeArena::default(), node);
    let slot = node.packed();
    runtime.borrow().snapshot().put(
        slot,
        MeasuredElement {
            rect: BOX,
            children: Box::new([]),
        },
    );
    (handle, runtime, slot)
}

#[test]
fn a_bound_handle_reads_every_named_edge() {
    // The read the placement props are built on: one method per edge, and no arithmetic left to the
    // caller. `Coord`/`Extent` are compared through `value` because that is the number.
    let (handle, _runtime, _slot) = bound();

    assert_eq!(handle.left().value(), Some(10.0));
    assert_eq!(handle.right().value(), Some(110.0));
    assert_eq!(handle.top().value(), Some(20.0));
    assert_eq!(handle.bottom().value(), Some(60.0));
    assert_eq!(handle.center_x().value(), Some(60.0));
    assert_eq!(handle.center_y().value(), Some(40.0));
    assert_eq!(handle.width().value(), Some(100.0));
    assert_eq!(handle.height().value(), Some(40.0));
}

#[test]
fn a_bound_handle_reads_every_named_point() {
    // The nine points are plain reads: nothing places against them, so they carry no handle.
    let (handle, _runtime, _slot) = bound();

    assert_eq!(handle.top_left(), Some(Point::new(10.0, 20.0)));
    assert_eq!(handle.top_center(), Some(Point::new(60.0, 20.0)));
    assert_eq!(handle.top_right(), Some(Point::new(110.0, 20.0)));
    assert_eq!(handle.center_left(), Some(Point::new(10.0, 40.0)));
    assert_eq!(handle.center(), Some(Point::new(60.0, 40.0)));
    assert_eq!(handle.center_right(), Some(Point::new(110.0, 40.0)));
    assert_eq!(handle.bottom_left(), Some(Point::new(10.0, 60.0)));
    assert_eq!(handle.bottom_center(), Some(Point::new(60.0, 60.0)));
    assert_eq!(handle.bottom_right(), Some(Point::new(110.0, 60.0)));
}

#[test]
fn an_unbound_handle_reads_nothing_rather_than_zero() {
    // The rule the type exists for: "not measured" is not a position. A zero here would place a
    // tooltip at the origin of a window it never asked about.
    let unbound = handle();

    assert_eq!(unbound.left().value(), None);
    assert_eq!(unbound.width().value(), None);
    assert_eq!(unbound.top_left(), None);
    assert_eq!(unbound.bottom_right(), None);
}

#[test]
fn a_reading_follows_the_box_when_it_moves() {
    // A deferred reading is re-read, not captured: the same `Coord` answers the new box after the
    // next snapshot. This is what lets a placement be resolved by layout rather than by a signal.
    let (handle, runtime, slot) = bound();
    let right = handle.right();
    assert_eq!(right.value(), Some(110.0));

    runtime.borrow().snapshot().put(
        slot,
        MeasuredElement {
            rect: ResolvedRect::builder()
                .x(50.0)
                .y(20.0)
                .width(100.0)
                .height(40.0)
                .build(),
            children: Box::new([]),
        },
    );

    assert_eq!(right.value(), Some(150.0), "the same reading, the new box");
    assert_eq!(handle.top_left(), Some(Point::new(50.0, 20.0)));
}

#[test]
fn a_clone_is_the_same_target_and_a_second_handle_is_not() {
    // What a shared scroll handle asks before it reports a re-bind: two viewports must be told apart
    // from one viewport publishing twice, and geometry cannot tell them apart — both have boxes.
    let first = handle();
    let second = handle();
    assert!(first.same_target(&first.clone()));
    assert!(!first.same_target(&second));
}

#[test]
fn a_memo_over_a_rect_reads_nothing_before_layout_and_never_follows_it() {
    // The honest boundary, in one probe. `rect()` is a pull from the frame's table, so a memo that
    // reads it derived from an *absence* — and nothing about the later layout invalidates it,
    // because a read records no subscription. The value is a sample, and the sample is stale by
    // design; a caller that wants to follow geometry samples per frame instead (`use_memo` cannot
    // turn `rect()` into a frame request, and it must not pretend to).
    use crate::foundation::snapshot::MeasuredElement as Measured;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let handle = ElementRef::new(Rc::clone(&runtime));
    let seen = handle.clone();

    let present = cx.enter(|| use_memo(move || seen.rect().is_some()));
    assert!(
        !present.get(),
        "an unbound handle has no box, and no zero rect to mistake for one"
    );

    // Layout runs: the same handle now reports a box.
    let node = NodeId::new(9, 1);
    handle.bind(&TreeArena::default(), node);
    runtime.borrow().snapshot().put(
        node.packed(),
        Measured {
            rect: BOX,
            children: Box::new([]),
        },
    );

    assert!(
        handle.rect().is_some(),
        "the direct read is the current frame"
    );
    assert!(
        !present.get(),
        "a memo is not a geometry subscription: the box appeared and the sample did not"
    );

    // A restarted derivation does see it — the sample is refreshed by re-deriving, not by layout.
    let present = cx.enter(|| use_memo(move || handle.rect().is_some()));
    assert!(present.get());
}
