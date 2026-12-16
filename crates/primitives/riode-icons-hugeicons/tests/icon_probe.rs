// Responsibility: Proof that the shorthand is a build-time lookup, and that the tag draws the mark.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::IntoElement;
use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime};
use riode_icons_hugeicons::*;
use riode_primitives_macros::view;

#[test]
fn the_shorthand_is_the_vendors_document_with_the_callers_ink() {
    let mark = riode_icons_hugeicons::icon!("minus-sign");
    assert!(mark.starts_with("<svg"), "{mark}");
    assert!(mark.contains("M20 12L4 12"), "the vendor's geometry: {mark}");
    assert!(
        mark.contains(r#"stroke="currentColor""#),
        "the ink is the caller's: {mark}"
    );
    assert!(!mark.contains("#141B34"), "the vendor's ink survived: {mark}");
    // A filled mark keeps its fill; a stroke keeps its width and round join.
    let bin = riode_icons_hugeicons::icon!("delete-02");
    assert!(bin.matches("currentColor").count() >= 4, "{bin}");
    assert!(bin.contains(r#"stroke-width="1.5""#), "{bin}");
}

#[test]
fn the_tag_resolves_the_name_at_build_and_mounts() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("icon", || {
        let _element = view! { <Icon i="minus-sign" size=32.0 /> }.into_element();
    });
    runtime.borrow_mut().end_build_window(true);
}
