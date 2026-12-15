// Responsibility: End-to-end proof of the two placement props — `display="none"`
// removes the box from the flow, `position="absolute"` anchors it out of it,
// and the legacy spellings (`layout_presence`, `absolute`) behave the same.

//! T5.4 in one file: a 200×120 column holds a 40-px box and a 20-px marker
//! under it. Hiding the first box by any of the flow spellings must move the
//! marker up to y=0; anchoring the first box absolutely must leave the marker
//! at y=40 and place the box against the parent's edge.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Anchor, Display, LayoutPresence, Position, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::group;
use riode_primitives_macros::view;

/// Lays out a 200×120 column with a 40-px `first` box and a 20-px marker under
/// it; returns the marker's y and the first box's rect.
fn layout(first: Element) -> (f32, riode_core::foundation::ResolvedRect) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let marker = ElementRef::new(Rc::clone(&runtime));
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .w(Size::Fixed(200.0))
            .h(Size::Fixed(120.0))
            .child(first)
            .child(
                group()
                    .w(Size::Fixed(20.0))
                    .h(Size::Fixed(20.0))
                    .bind_ref(marker.clone())
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let y = marker.rect().expect("the marker was laid out").y;
    let first_rect = engine.with_arena(|arena, root| {
        let child = *arena.children(root).first().expect("the first box");
        arena.get(child).resolved_rect
    });
    (y, first_rect)
}

/// The first box built through the view macro with the given flow/position props.
macro_rules! view_box {
    ($($attrs:tt)*) => {
        riode_core::dsl::IntoElement::into_element({
            view! {
                <g w=40.0 h=40.0 $($attrs)* />
            }
        })
    };
}

#[test]
fn display_none_removes_the_box_from_the_flow() {
    let (_, control) = layout(view_box! {});
    let (y, _) = layout(view_box! { display = "none" });
    assert_eq!(control.y, 0.0, "the control starts at the top");
    assert_eq!(y, 0.0, "`display=\"none\"` frees the 40-px slot");
}

#[test]
fn layout_presence_absent_behaves_the_same_as_display_none() {
    let (y, _) = layout(view_box! { layout-presence = "absent" });
    assert_eq!(y, 0.0, "the legacy spelling keeps its meaning");
}

#[test]
fn position_absolute_anchors_out_of_the_flow() {
    let (y, rect) = layout(view_box! { position = "absolute" anchor = "bottom-right" });
    assert_eq!(y, 0.0, "an absolute box is excluded from the flow");
    assert_eq!(
        (rect.x, rect.y),
        (160.0, 80.0),
        "the box sits against the parent's bottom-right corner"
    );
}

#[test]
fn the_absolute_bool_alias_behaves_the_same_as_position_absolute() {
    let (y, rect) = layout(view_box! { absolute = true anchor = "bottom-right" });
    assert_eq!(y, 0.0);
    assert_eq!((rect.x, rect.y), (160.0, 80.0));
}

#[test]
fn the_builder_takes_the_new_enums_directly() {
    let (display_y, _) = layout(
        group()
            .w(Size::Fixed(40.0))
            .h(Size::Fixed(40.0))
            .display(Display::None)
            .into_element(),
    );
    let (alias_y, _) = layout(
        group()
            .w(Size::Fixed(40.0))
            .h(Size::Fixed(40.0))
            .layout_presence(LayoutPresence::Absent)
            .into_element(),
    );
    assert_eq!(display_y, alias_y, "the enum and its alias agree");

    let (_, rect) = layout(
        group()
            .w(Size::Fixed(40.0))
            .h(Size::Fixed(40.0))
            .position(Position::Absolute)
            .anchor(Anchor::BottomRight)
            .into_element(),
    );
    assert_eq!((rect.x, rect.y), (160.0, 80.0));
}
