// Responsibility: Proof of T5.6 — the positional passthrough bundle builds, spreads
// onto a component's box, and stays strictly positional.

//! A component that takes `props: GroupPositionProps` and spreads it onto its
//! own `<g>` receives exactly the positional vocabulary at its call site:
//! w/h, margins, and parent-relative placement. No layout prop (`col`, `gap`,
//! `p`) and no paint prop is on the bundle, so a caller can place a component
//! but never re-arrange or repaint its insides.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::foundation::{Size, Sizing};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_macros::component;
use riode_core::dsl::IntoElement;
use riode_primitives_macros::view;

use super::GroupPositionProps;

static CAPTURED: std::sync::Mutex<Option<(Option<Sizing>, f32, riode_core::foundation::Position)>> =
    std::sync::Mutex::new(None);

#[component]
fn BundleCard(props: GroupPositionProps) -> impl IntoElement {
    // The body applies the same bundle its box receives, and records the
    // resulting def for the test to inspect — the spread site is the box.
    let def = props.clone().apply_to(crate::group::build()).into_def();
    *CAPTURED.lock().unwrap() = Some((def.width, def.core.margin.left.points().get(), def.placement.position));
    view! { <g {..props} h=64.0 /> }
}

#[test]
fn a_component_tag_positional_props_land_on_the_box() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    // T6.8: a positional bundle reaches the box only as a VALUE — the
    // wholesale `props={…}` slot (or an `#[prop(expand)]` gather). Flat
    // `w=280` on the tag is surface, not bundle.
    cx.enter_keyed("passthrough", || {
        let props = GroupPositionProps::new().w(320.0).ml(8.0);
        let _el = BundleCardProps::props().props(props).build();
    });
    let (width, ml, absolute) = CAPTURED.lock().unwrap().take().unwrap();
    assert_eq!(width, Some(Sizing::of(Size::Fixed(320.0))));
    assert_eq!(ml, 8.0);
    assert!(!absolute.is_absolute());
}

#[test]
fn the_bundle_writes_the_same_fields_the_attributes_write() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("bundle", || {
        let p = GroupPositionProps::new().w(320.0).h(120.0).mx(4.0);
        p.apply_to(crate::group::build()).into_def()
    });
    assert_eq!(def.width, Some(Sizing::of(Size::Fixed(320.0))));
    assert_eq!(def.height, Some(Sizing::of(Size::Fixed(120.0))));
    assert_eq!(def.core.margin.left.points().get(), 4.0);
    assert_eq!(def.core.margin.right.points().get(), 4.0);
}
