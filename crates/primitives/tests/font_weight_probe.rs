// Responsibility: A type weight is stated as a word or a number, and both reach the shaper as one
// `wght` value.

//! `fw` is the one scalar on a run with no unit, so it is the one that needs a word set rather than
//! a number: `fw="bold"` reads like the stylesheet it came from, and `fw=700` stays legal because a
//! variable font takes the number. The word is resolved at macro time — the grammar emits a `u16`
//! literal — so nothing about this costs a lookup per frame.
//!
//! Three things are pinned: the nine CSS names and their `wght` values, the two spellings of each
//! (`semibold` and `semi-bold`), and the fact that a number still passes through rather than being
//! forced to a name.

use riode_core::dsl::IntoElement;
use riode_primitives::group::group;
use riode_primitives::text;

/// The grammar's answer for one written value: this is what `fw="…"` lowers to.
macro_rules! weight {
    ($value:literal) => {{
        let weight: u16 = riode_primitives::__riode_text_fw_prop!($value);
        weight
    }};
}

#[test]
fn the_nine_names_are_their_wght_values() {
    assert_eq!(weight!("thin"), 100);
    assert_eq!(weight!("extralight"), 200);
    assert_eq!(weight!("light"), 300);
    assert_eq!(weight!("regular"), 400);
    assert_eq!(weight!("medium"), 500);
    assert_eq!(weight!("semibold"), 600);
    assert_eq!(weight!("bold"), 700);
    assert_eq!(weight!("extrabold"), 800);
    assert_eq!(weight!("black"), 900);
}

#[test]
fn the_spelling_is_forgiving_and_the_number_still_passes() {
    // A hyphen and a case are the author's business, not the grammar's.
    assert_eq!(weight!("Semi-Bold"), 600);
    assert_eq!(weight!(" extra light "), 200);
    // A `wght` number is a weight too: that is what a variable font takes.
    assert_eq!(weight!("650"), 650);
    assert_eq!(weight!("1000"), 1000);
}

#[test]
fn the_word_sets_a_run_and_a_container_run() {
    // The leaf states its own weight…
    let leaf = text("x").fw(weight!("bold"));
    assert_eq!(leaf.resolved_config().weight, 700);
    // …and a container states it for the anonymous runs it owns.
    let container = group().text_fw(weight!("semibold"));
    let _ = IntoElement::into_element(container);
}

#[test]
fn the_two_attributes_read_the_word() {
    // `fw=` on the leaf and `text:fw=` on the container are the same row, so both spellings take
    // the grammar: this test compiles, which is the assertion — a string reaching a `u16` slot is a
    // type error, so a `&str` that builds proves the grammar answered.
    use std::cell::RefCell;
    use std::rc::Rc;

    use riode_core::reactive::{Cx, ReactiveRuntime};
    use riode_primitives_macros::view;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let _ = cx.enter_keyed("root", || {
        IntoElement::into_element(view! {
            <col text:fw="semibold">
                <text fw="bold">"hello"</text>
            </col>
        })
    });
    runtime.borrow_mut().end_build_window(true);
}

#[test]
fn a_span_in_a_paragraph_reads_the_same_word() {
    // The rich-text half: a `<span>` styles bytes of one paragraph, and its `fw` is the same row a
    // run's is — so `"bold"` is a weight here too, not a type error.
    use std::cell::RefCell;
    use std::rc::Rc;

    use riode_core::reactive::{Cx, ReactiveRuntime};
    use riode_primitives_macros::view;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let _ = cx.enter_keyed("root", || {
        IntoElement::into_element(view! {
            <text>"one "<span fw="bold" fs="13pt">"two"</span></text>
        })
    });
    runtime.borrow_mut().end_build_window(true);
}
