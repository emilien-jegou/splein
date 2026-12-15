// Responsibility: Proof that `scrollable` carries an arm and that what being a viewport implies follows it.

//! A viewport *implies* three things — it clips, it scrolls and it has a rubber band to spend — and none
//! is written by the `scrollable` setter: `settled_scroll` states the implication once, where the layout
//! is read, so the axis, a plain statement and an arm all resolve through the same rule. An arm that is
//! inert states *nothing* rather than `false`, which is what lets the axis's implication stand.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{ClipAxes, Key};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_primitives::scroll::ScrollAxis;

fn state(engine: &Engine) -> (bool, ClipAxes) {
    engine.with_arena(|arena, _root| {
        let id = arena
            .node_for_key(&Key::from("pane"))
            .expect("the pane node");
        let node = arena.get(id);
        (node.style.scrollable, node.style.clip)
    })
}

#[test]
fn a_scrollable_arm_withdraws_the_hint_and_lets_it_back() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));

    let (root, hinted) = cx.enter_keyed("host", || {
        let hinted = Signal::new(Rc::clone(&runtime), false);
        let pane: Element = riode_primitives::group::build()
            .key("pane")
            .axis(ScrollAxis::Vertical)
            .w(200.0)
            .h(100.0)
            .gated(move || hinted.get(), |g| g.scrollable(false))
            .into_element();
        let element: Element = riode_primitives::group::build()
            .w(400.0)
            .h(200.0)
            .child(pane)
            .into_element();
        (element, hinted)
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        state(&engine),
        (true, ClipAxes::BOTH),
        "a scroll axis makes the box a viewport, clip included, with nothing else stated"
    );

    // The arm states the opposite, and the fold takes the author's word for it — while the clip the axis
    // implies stays.
    hinted.set(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        state(&engine),
        (false, ClipAxes::BOTH),
        "an arm withdraws the hint; the axis's clip stays"
    );

    // And it lets go: the arm states nothing at all, so the implication is back.
    hinted.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        state(&engine),
        (true, ClipAxes::BOTH),
        "an inert arm states nothing, so the axis's implication stands"
    );
}
