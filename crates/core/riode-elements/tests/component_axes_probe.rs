// Responsibility: Audit that `#[component(axes(...))]` generates the axis export
// a component tag's conditions will test against.

//! One declaration — `#[component(axes(hovered, pressed))]` — must produce the
//! component's `AXES` const and the `HasAxes` impl, with the engine vocabulary
//! as the only legal names and the declaration order as the bit order. Nothing
//! in the build notices when an axis is dropped from a hand-written list, so
//! this probe names them: removing one is a test failure, not a silent
//! narrowing of the DSL.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::{declares, HasAxes};
use riode_core::dsl::{Element, IntoElement};
use riode_macros::component;
use riode_elements::group::group;
use riode_elements::text::text;
use riode_elements_macros::view;

#[component(axes(hovered, pressed))]
fn Button(label: String) -> impl IntoElement {
    view! {
        <g row>
            <text s=13>{label}</text>
        </g>
    }
}

#[test]
fn a_component_declares_its_axes_from_one_annotation() {
    let axes = Button::AXES;
    assert_eq!(axes.len(), 2, "the annotation is the whole vocabulary");
    for name in ["hovered", "pressed"] {
        assert!(
            declares(axes, name),
            "`<Button>` must declare `@{name}`"
        );
    }
    assert!(
        !declares(axes, "disabled"),
        "an axis the component did not declare must not resolve"
    );
}

#[test]
fn the_has_axes_impl_carries_the_same_list() {
    assert_eq!(<Button as HasAxes>::AXES, Button::AXES);
}

#[test]
fn declaration_order_is_the_bit_order() {
    let axes = Button::AXES;
    assert_eq!(axes[0].name, "hovered");
    assert_eq!(axes[1].name, "pressed");
    assert_eq!(axes[0].kind, riode_core::dsl::axis::AxisKind::Momentary);
}

#[test]
fn the_component_still_builds_under_the_annotation() {
    let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = riode_core::reactive::Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("button", || {
        let _el: Element = ButtonProps::props().label("go".to_string()).build();
    });
}
