// Responsibility: Pin that a *static* `scroll_offset_x`/`_y` moves the box it is stated on.
//
// The two props only exist as a transform binding — layout reads nothing from them — and the prop
// resolver used to hand back a static value with no binding. So `scroll-offset-x={-pad}` on a group
// stated a translation and moved nothing, which is the kind of silence that leaves a canvas drawing
// its first cell under its box's corner. A signal-spelled offset always worked, because a dynamic
// prop *is* a binding; this is about the literal spelling behaving the same.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::group;

#[test]
fn a_static_scroll_offset_translates_the_box() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter(|| {
        let moved = group()
            .key("moved")
            .scroll_offset_x(-96.0)
            .scroll_offset_y(-48.0)
            .child(
                group()
                    .key("marker")
                    .w(Size::Fixed(10.0))
                    .h(Size::Fixed(10.0))
                    .into_element(),
            )
            .into_element();
        group()
            .col()
            .w(Size::fill())
            .h(Size::fill())
            .child(moved)
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(300)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    let rect = engine
        .nodes()
        .absolute_rect("marker")
        .expect("the marked box is laid out");
    // `scroll_offset_x` is the *offset*, so the translation is its negation: stating -96 moves the
    // box 96 px to the right, which is what a canvas does to place index 0 inside its box.
    assert_eq!(
        (rect.x, rect.y),
        (96.0, 48.0),
        "a static scroll offset is the translation it names"
    );
}
