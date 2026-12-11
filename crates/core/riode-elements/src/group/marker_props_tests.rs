// Responsibility: Proof of T6.1/T6.2 — a `#[props]` bundle's attributes
// gather at a component tag and land on the body's box via `apply_to`.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_elements_macros::{Props, view};
use riode_macros::component;
use riode_primitives::fill::fill;
use riode_primitives::primitives::fill::Paint;

/// A bundle in a user crate: one field per attribute, `#[prop(grammar = …)]`
/// naming the string form. `Default` comes from the derive (all `None`).
#[derive(Clone, Props)]
pub(crate) struct CardPaint {
    #[prop(grammar = paint)]
    pub fill: Option<Paint>,
}

#[component]
fn Card(#[prop(expand)] paint: CardPaint) -> impl IntoElement {
    let applied = paint.clone().apply_to(crate::group::build()).into_def();
    *CAPTURED.lock().unwrap() = Some(applied.paint.surface.is_some());
    view! { <g {..paint} /> }
}

static CAPTURED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

#[test]
fn the_bundle_lands_on_the_box_through_the_gather() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_keyed("card", || {
        let paint = CardPaint {
            fill: Some(Paint::from(riode_core::foundation::Color::hex(0x1C1C22))),
        };
        let _el: Element = view! { <Card {..paint} /> };
    });
    let captured = CAPTURED.lock().unwrap().take();
    assert_eq!(captured, Some(true), "the caller's fill landed on the box");
}
