// Responsibility: Proof that a reading follows its box, keeps its shift, and answers None while the
// box it names has not been measured.

use super::*;
use crate::foundation::snapshot::MeasuredElement;
use crate::reactive::ReactiveRuntime;
use crate::tree::{NodeId, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

/// A rect wide enough that every edge is a different number, so a wrong edge cannot pass by luck.
const BOX: ResolvedRect = ResolvedRect {
    x: 10.0,
    y: 20.0,
    width: 100.0,
    height: 40.0,
};

/// A handle bound to a node that this frame's snapshot reports as `BOX`.
fn bound() -> ElementRef {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = ElementRef::new(Rc::clone(&runtime));
    let node = NodeId::new(7, 1);
    handle.bind(&TreeArena::default(), node);
    runtime.borrow().snapshot().put(
        node.packed(),
        MeasuredElement {
            rect: BOX,
            children: Box::new([]),
        },
    );
    handle
}

#[test]
fn a_stated_reading_is_the_number_it_was_given() {
    assert_eq!(Coord::stated(40.0).value(), Some(40.0));
    assert_eq!(Extent::from(12.0).value(), Some(12.0));
}

#[test]
fn every_edge_reads_its_own_number() {
    let handle = bound();
    let read = |edge| Coord::of(handle.clone(), edge).value();

    assert_eq!(read(Edge::Left), Some(10.0));
    assert_eq!(read(Edge::Right), Some(110.0));
    assert_eq!(read(Edge::Top), Some(20.0));
    assert_eq!(read(Edge::Bottom), Some(60.0));
    assert_eq!(read(Edge::CenterX), Some(60.0));
    assert_eq!(read(Edge::CenterY), Some(40.0));
    assert_eq!(Extent::of(handle.clone(), Edge::Width).value(), Some(100.0));
    assert_eq!(Extent::of(handle, Edge::Height).value(), Some(40.0));
}

#[test]
fn an_unbound_reading_is_none_rather_than_zero() {
    // The distinction the whole type exists for: "not measured" is not a position, and a layout
    // that read it as zero would place the box at the origin of a window it never asked about.
    let orphan = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));
    assert_eq!(Coord::of(orphan.clone(), Edge::Right).value(), None);
    assert_eq!(Extent::of(orphan, Edge::Width).value(), None);
}

#[test]
fn a_shift_keeps_the_edge_it_read() {
    let handle = bound();
    let shifted = Coord::of(handle.clone(), Edge::Right) - 8.0;

    assert_eq!(shifted.value(), Some(102.0));
    assert_eq!((Coord::of(handle, Edge::Top) + 4.0).value(), Some(24.0));
    assert_eq!((Extent::stated(100.0) - 8.0).value(), Some(92.0));
}

#[test]
fn a_shifted_reading_still_answers_none_when_unmeasured() {
    // A shift is arithmetic on a number that does not exist yet, not a claim that it is zero.
    let orphan = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));
    assert_eq!((Coord::of(orphan, Edge::Bottom) - 8.0).value(), None);
}
