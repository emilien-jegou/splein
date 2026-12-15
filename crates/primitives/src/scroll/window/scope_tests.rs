// Responsibility: Proof that a window can be built where its cells are built — inside a drain-time
// segment closure — and that it reports what a body-built window reports for the same inputs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode_core::dsl::{ChildSegment, IntoElement};
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;

use super::super::{ScrollArea, ScrollAxes, ScrollOffsets};
use super::units::CoordRange;
use super::{ScrollTrack, ScrollWindow};

/// A vertical viewport 140 px tall, looking at the top of its content.
fn area(runtime: &Rc<RefCell<ReactiveRuntime>>) -> ScrollArea {
    let visible = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(300.0)
        .height(140.0)
        .build();
    ScrollArea {
        axes: ScrollAxes::Y,
        visible: Signal::new(Rc::clone(runtime), visible),
        viewport: Signal::new(Rc::clone(runtime), visible),
        offset: Signal::new(Rc::clone(runtime), ScrollOffsets::default()),
        max: Signal::new(Rc::clone(runtime), ScrollOffsets::default()),
        reveal: Rc::new(|_, _, _| false),
        scroll_to: Rc::new(|_| {}),
    }
}

/// The claim the window's own documentation makes: it needs a runtime, not a component body. A
/// segment closure runs at drain time, inside the scope the reconciler installs, and a window built
/// there must report exactly what one built in a body reports — otherwise a window could only be
/// constructed before its cells, and a builder that *is* a cell list could not exist.
#[test]
fn a_window_built_inside_a_segment_closure_reports_the_body_range() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));

    let drained: Rc<Cell<Option<CoordRange>>> = Rc::new(Cell::new(None));
    let (root, in_body) = cx.enter(|| {
        let area = area(&runtime);
        let in_body = ScrollWindow::rows(area.clone(), ScrollTrack::uniform(20.0)).range();
        let drained = Rc::clone(&drained);
        let segment = ChildSegment::Dynamic(Rc::new(move || {
            let window = ScrollWindow::rows(area.clone(), ScrollTrack::uniform(20.0));
            drained.set(Some(window.range()));
            Vec::new()
        }));
        let element = IntoElement::into_element(
            super::super::super::group::build()
                .h(140.0)
                .child_segments(vec![segment]),
        );
        (element, in_body)
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(300)
        .height(140)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let from_segment = drained.take().expect("the drain built a window of its own");
    assert_eq!(
        from_segment, in_body,
        "a window built at drain time is the window a body builds"
    );
}
