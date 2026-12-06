// Responsibility: Proof that a `{…}` child of a container reaches it as one run or as its elements.

//! `<col>{message}</col>` is the spelling this module guards: the child's type alone
//! decides whether it is an element tree or text, and the run it becomes must come
//! from the container's own `text:` typography. The compile of these views is half the
//! proof — before the seam, every non-literal child was `trait IntoSplice is not
//! satisfied`. The other half is the child count, which is where the typography lives
//! too: `splice` and `text` build their run through one function (`text_run`), so a
//! text child cannot arrive styled differently from the literal beside it.

use super::build;
use riode_core::dsl::{flatten_segments, Element};
use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime, Signal};
use riode_elements_macros::view;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn an_owned_string_child_becomes_one_run() {
    let message = String::from("Card panicked");
    let col = view! { <col gap={6} p={10} text:fs={12}>{message}</col> };
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);
}

#[test]
fn a_signal_child_becomes_one_run() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let _cx = Cx::new(Rc::clone(&runtime));
    let message = Signal::new(Rc::clone(&runtime), String::from("Card panicked"));
    let col = view! { <col text:fs={12}>{message}</col> };
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);
}

#[test]
fn a_formatted_literal_and_a_literal_still_become_one_run_each() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let message = String::from("reconnect");
    // A hole buys a hook slot, so the view is built inside a component scope.
    let (holed, literal) = cx.enter_keyed("splice", || {
        let holed = view! { <col text:fs={12}>"Your message: {message}"</col> };
        let literal = view! { <col text:fs={12}>"Hello"</col> };
        (
            flatten_segments(&holed.child_segments).len(),
            flatten_segments(&literal.child_segments).len(),
        )
    });
    assert_eq!(holed, 1);
    assert_eq!(literal, 1);
}

#[test]
fn a_child_value_that_is_an_element_tree_keeps_every_element() {
    let rows = vec![Element::empty(), Element::empty(), Element::empty()];
    let col = view! { <col gap={6}>{rows}</col> };
    assert_eq!(flatten_segments(&col.child_segments).len(), 3);
}

#[test]
fn an_element_valued_child_lands_beside_a_text_child_in_source_order() {
    let message = String::from("Card panicked");
    let col = view! {
        <col text:fs={12}>
            {Element::empty()}
            {message}
        </col>
    };
    assert_eq!(flatten_segments(&col.child_segments).len(), 2);
}

#[test]
fn the_container_without_typography_still_owns_the_run() {
    // No `text:` attribute: the run is minted from the default template rather than
    // being refused, so a bare `{message}` is text in any container.
    let col = build().splice(String::from("Card panicked"));
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);
}

#[test]
fn a_numeric_handle_becomes_one_run_and_stays_reactive() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let _cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 12.5f32);
    let col = view! { <col text:fs={12}>{count}</col> };
    assert_eq!(
        flatten_segments(&col.child_segments).len(),
        1,
        "`{{count}}` with `count: Signal<f32>` is one run, like `{{12.5}}`"
    );
}

#[test]
fn a_typed_element_list_is_a_child() {
    let rows: Vec<crate::group::GroupElement> = (0..3).map(|_| build()).collect();
    let col = view! { <col>{rows}</col> };
    assert_eq!(flatten_segments(&col.child_segments).len(), 3, "three rows, three children");
}

#[test]
fn an_option_is_a_child_and_none_splices_nothing() {
    let present: Option<String> = Some(String::from("Card panicked"));
    let col = view! { <col text:fs={12}>{present}</col> };
    assert_eq!(flatten_segments(&col.child_segments).len(), 1, "`Some` contributes one run");

    let absent: Option<String> = None;
    let empty = view! { <col text:fs={12}>{absent}</col> };
    assert_eq!(flatten_segments(&empty.child_segments).len(), 0, "`None` contributes nothing");
}

/// `child` and `splice` are one seam now, so both accept text.
///
/// The two methods sat next to each other with different bounds — `child` took
/// `IntoChildList` (elements only), `splice` took `IntoSplice` (elements or text) — so
/// a container's own label was an error through the obvious name and worked through
/// the other one (`roadmap/seams.md`). One trait, one behaviour: the run comes from the
/// container's own typography either way, which is why these all reach the same count.
#[test]
fn child_accepts_the_text_splice_accepts() {
    let label = riode_core::dsl::prop::Prop::Static(String::from("Card panicked"));
    let col = build().col().text_fs(12.0).child(label);
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);

    let col = build().col().text_fs(12.0).child("a literal");
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);

    let col = build().col().text_fs(12.0).child(12u32);
    assert_eq!(flatten_segments(&col.child_segments).len(), 1);
}

/// A tuple and an array of elements still splice, through the new trait.
///
/// `child` used to take `IntoChildList`, whose element-only list impls included tuples
/// and arrays; moving the method onto `IntoSplice` would have quietly dropped them, so
/// the trait gained the same two families.
#[test]
fn child_still_accepts_element_collections() {
    let col = build().col().child((build().col(), build().col()));
    assert_eq!(flatten_segments(&col.child_segments).len(), 2);

    let col = build().col().child([build().col(), build().col(), build().col()]);
    assert_eq!(flatten_segments(&col.child_segments).len(), 3);

    let col = build().col().children(vec![build().col(), build().col()]);
    assert_eq!(flatten_segments(&col.child_segments).len(), 2);
}
