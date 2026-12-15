// Responsibility: Tests axis-typed conditional props.

use super::*;

#[test]
fn a_condition_may_state_the_axis() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let _root = cx.enter_keyed("root", || {
        riode_core::dsl::IntoElement::into_element(view! {
            <g w=200.0 h=200.0
                if @hovered { col }
            />
        })
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(_root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    // Building is the assertion: the arm is accepted, and the box it runs on declares the axis
    // its condition reads.
    let (_handle, bits) = declared_handle(&engine);
    assert!(
        bits.declares("hovered"),
        "the axis the arm states is the tag's own"
    );
}
