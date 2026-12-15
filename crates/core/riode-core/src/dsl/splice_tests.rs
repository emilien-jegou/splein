// Responsibility: Proof that a child value is routed by its type — text through the container's run, elements untouched.

//! The seam's whole job is one decision, so the tests make that decision visible:
//! a text value never reaches the child list as itself, and an element value never
//! asks for a run. The run factory is a recorder here, which is how the string a
//! container would receive becomes readable.

use super::imports::*;
use super::{view_child, IntoSplice};
use std::cell::RefCell;
use std::rc::Rc;

/// A run factory that records every string handed to it.
fn recorder() -> (
    Rc<RefCell<Vec<String>>>,
    impl FnMut(Prop<String>) -> Element,
) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let run = move |content: Prop<String>| {
        sink.borrow_mut().push(content.evaluate());
        Element::empty()
    };
    (seen, run)
}

/// Splices one value through a recording run and asserts what the run was asked for.
#[track_caller]
fn assert_text(splice: impl FnOnce(&mut dyn FnMut(Prop<String>) -> Element), expected: &str) {
    let (seen, mut run) = recorder();
    splice(&mut run);
    assert_eq!(*seen.borrow(), vec![expected.to_string()]);
}

#[test]
fn every_text_spelling_arrives_as_one_run() {
    assert_text(
        |run| String::from("Card panicked").splice_into(&mut Vec::new(), run),
        "Card panicked",
    );
    assert_text(
        |run| "Card panicked".splice_into(&mut Vec::new(), run),
        "Card panicked",
    );
    assert_text(
        |run| Prop::Static(String::from("Card panicked")).splice_into(&mut Vec::new(), run),
        "Card panicked",
    );
    // The displayed literals `IntoProp<String>` already accepts, so `{count}` reads as
    // text in a child position exactly as `count={7}` does in an attribute.
    assert_text(|run| 12.5f32.splice_into(&mut Vec::new(), run), "12.5");
    assert_text(|run| 12u32.splice_into(&mut Vec::new(), run), "12");
    assert_text(|run| true.splice_into(&mut Vec::new(), run), "true");
}

#[test]
fn a_signal_child_reads_its_value_through_the_container_run() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let message = Signal::new(Rc::clone(&runtime), String::from("Card panicked"));
    assert_text(
        |run| message.splice_into(&mut Vec::new(), run),
        "Card panicked",
    );
}

#[test]
fn an_element_value_lands_as_itself_and_never_builds_a_run() {
    let (seen, mut run) = recorder();
    let out = view_child(Element::empty(), &mut run);
    assert_eq!(out.len(), 1);
    assert!(seen.borrow().is_empty(), "an element is not text");
}

#[test]
fn an_element_tree_keeps_every_child_and_builds_no_run() {
    let (seen, mut run) = recorder();
    let out = view_child(vec![Element::empty(), Element::empty()], &mut run);
    assert_eq!(out.len(), 2);
    assert!(seen.borrow().is_empty());
}
