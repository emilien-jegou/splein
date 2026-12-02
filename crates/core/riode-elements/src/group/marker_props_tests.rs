// Responsibility: Proof of T5.7 — a component's paint markers ride the same
// GroupViewProp contract a `<g>` attribute uses, duplicates collide loudly.

//! The reserved `paint: GroupMarkerProps` argument, alone: the builder gains
//! one setter per standard paint marker (the name is the detection — no
//! annotation lists anything), the body spreads the bundle onto its own
//! `<g {..paint}>`, and the value lands in the marker's paint slot — the
//! same stage a direct attribute would.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::foundation::Color;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_macros::component;
use riode_elements_macros::view;
use riode_primitives::props::fill;
use riode_primitives::primitives::fill::Paint;

use super::GroupMarkerProps;

static CAPTURED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

#[component]
fn Card(paint: GroupMarkerProps) -> impl IntoElement {
    let applied = paint.apply_to(crate::group::build()).into_def();
    *CAPTURED.lock().unwrap() = Some(applied.paint.surface.is_some());
    view! { <g {..paint} /> }
}

#[test]
fn a_declared_marker_setter_records_the_marker() {
    let bundle = GroupMarkerProps::new().prop::<fill>(Paint::from(Color::hex(0x1C1C22)));
    assert_eq!(bundle.names(), vec!["fill"]);
    assert!(!bundle.is_empty());
}

#[test]
fn a_duplicate_marker_collides_loudly() {
    let result = std::panic::catch_unwind(|| {
        let _ = GroupMarkerProps::new()
            .prop::<fill>(Paint::from(Color::hex(0x1C1C22)))
            .prop::<fill>(Paint::from(Color::hex(0x2A2A30)));
    });
    assert!(result.is_err(), "a second `fill` in one bundle must panic");
}

#[test]
fn the_bundle_applies_onto_the_element() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("markers", || {
        let paint = GroupMarkerProps::new().prop::<fill>(Paint::from(Color::hex(0x1C1C22)));
        paint.apply_to(crate::group::build()).into_def()
    });
    assert!(
        def.paint.surface.is_some(),
        "the fill marker did not land in the group's paint: {:?}",
        def.paint
    );
}

#[test]
fn the_component_macro_wires_the_paint_annotation() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_keyed("card", || {
        // The builder gained `.fill(...)` from the paint(...) annotation and
        // passes the bundle to the body, which spreads it onto the box.
        let _el = CardProps::props()
            .fill(Paint::from(Color::hex(0x1C1C22)))
            .build();
    });
    let captured = CAPTURED.lock().unwrap().take();
    assert_eq!(
        captured,
        Some(true),
        "the caller's fill marker did not land on the component's box"
    );
}
