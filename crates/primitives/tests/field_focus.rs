// Responsibility: End-to-end proof of the field's press-to-focus — pressing an empty field (placeholder showing, or not) makes the run the focus owner.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Key;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::field::input::InputProps;
use riode_primitives::Input_attr;
use riode_primitives_macros::view;

/// Mounts an empty field with a placeholder and presses the middle of its
/// box; returns the engine's focus owner after the press.
fn press_an_empty_field() -> Option<Key> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        view! { <Input placeholder={"Search".to_string()} w=280 h=36 /> }.into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        engine.focused_content(),
        None,
        "nothing owns focus before the press"
    );
    // The middle of the 280×36 box: the padding beside the empty run's line.
    engine.queue_pointer_down(140.0, 18.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.focused_content()
}

#[test]
fn pressing_an_empty_field_focuses_its_run() {
    assert_eq!(
        press_an_empty_field(),
        Some(Key::new("field-run")),
        "the press reached the box and focused the run inside it"
    );
}
