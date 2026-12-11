// Responsibility: Proof that a viewport states its own vocabularies as words — `scrollbar="auto"` and
// `snap="start"` parse while compiling, and a wrong word is a diagnostic rather than a log line.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::dsl::element::Element;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_primitives::scroll::{ScrollView, ScrollViewProps};
use riode_primitives::ScrollView_attr;
use riode_primitives_macros::view;

#[test]
fn the_viewport_vocabularies_are_words() {
    // Each of these is parsed by `group::syntax::<name>::__prop!` before it reaches the component, so
    // the style never meets a `&str` and a wrong word is a diagnostic at the call site. These are the
    // component's props — `scrollbar` and `snap` are what a viewport says about itself, and the raw
    // `<scroll>` element has no thumb to describe.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let roots: Vec<Element> = vec![
        cx.enter_keyed("auto", || {
            view! { <ScrollView axis="y" w=100.0 h=100.0 scrollbar="automatic" snap="start"><g w=10.0 h=10.0 /></ScrollView> }
                .into_element()
        }),
        cx.enter_keyed("always", || {
            view! { <ScrollView axis="both" w=100.0 h=100.0 scrollbar="always" snap="center"><g w=10.0 h=10.0 /></ScrollView> }
                .into_element()
        }),
        cx.enter_keyed("hidden", || {
            view! { <ScrollView axis="x" w=100.0 h=100.0 scrollbar="hidden" snap="none"><g w=10.0 h=10.0 /></ScrollView> }
                .into_element()
        }),
        // The aliases the previous enum used still read: `overlay` is "when scrolling", `visible` is
        // "always".
        cx.enter_keyed("overlay", || {
            view! { <ScrollView axis="y" w=100.0 h=100.0 scrollbar="overlay" snap="end"><g w=10.0 h=10.0 /></ScrollView> }
                .into_element()
        }),
        cx.enter_keyed("visible", || {
            view! { <ScrollView axis="y" w=100.0 h=100.0 scrollbar="visible"><g w=10.0 h=10.0 /></ScrollView> }.into_element()
        }),
    ];
    assert_eq!(roots.len(), 5);
    runtime.borrow_mut().end_build_window(true);
}
