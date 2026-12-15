// Responsibility: Pin where a context prop may be read. `scroll_area()` is a marker, not a value:
// it resolves against the retained ancestor chain during node evaluation, so a component *body*
// cannot read it and a segment builder can. The three example components in `scroll_demo` read it
// in their bodies for a while, which the panic boundary turned into a placeholder — this is the
// contract that failure was missing.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{ChildSegment, IntoElement};
use riode_core::foundation::{Chain, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::group;
use riode_primitives::scroll::{scroll_area, ScrollArea, ScrollAxes, ScrollAxis};

/// A viewport 400 × 300, publishing to a child that reads the marker where its cells are built.
fn page(seen: Rc<RefCell<Option<ScrollArea>>>) -> riode_core::dsl::element::Element {
    let marker = scroll_area();
    let consumer = group()
        .w(Size::fill())
        .h(Size::fill())
        .child_segments(vec![ChildSegment::Dynamic(Rc::new(move || {
            let area = marker.clone().evaluate();
            *seen.borrow_mut() = Some(area);
            Vec::new()
        }))])
        .into_element();
    let scroller = group()
        .scroll(ScrollAxis::Both)
        .w(Size::fill())
        .h(Size::fill())
        .thumb_fill(Chain::empty())
        .child(consumer)
        .into_element();
    // The viewport is a child of a sized root: `Fill` resolves against a parent, and a root has none.
    group()
        .col()
        .w(Size::fill())
        .h(Size::fill())
        .child(scroller)
        .into_element()
}

#[test]
fn a_context_prop_resolves_inside_a_segment_builder() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let seen = Rc::new(RefCell::new(None));
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter(|| page(Rc::clone(&seen)));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(300)
        .call();
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..4 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    let area = seen
        .borrow()
        .clone()
        .expect("the segment builder read the nearest viewport");
    // `BOTH` is not the default axis set, so the resolved area can only be this viewport's.
    assert_eq!(
        area.axes,
        ScrollAxes::BOTH,
        "the marker resolved to the nearest viewport, not to a fallback"
    );
}
