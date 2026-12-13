// Responsibility: Proof that the picker head moves through its three states and learns availability from the answer.

use std::path::PathBuf;

use crate::picker::{FilePicker, PickState, Picked};
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use std::cell::RefCell;
use std::rc::Rc;

/// A picker whose runtime is kept alive for the length of the test, with the ambient installed so
/// signals resolve.
fn head() -> (Rc<RefCell<ReactiveRuntime>>, FilePicker) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let picker = FilePicker::new(Rc::clone(&runtime));
    (runtime, picker)
}

/// A fresh picker has asked for nothing, and says no portal is present yet.
#[test]
fn a_fresh_picker_is_idle_and_unavailable() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let picker = FilePicker::new(Rc::clone(&runtime));
    assert_eq!(picker.state().get(), PickState::Idle);
    assert!(!picker.available().available().get());
    assert!(!picker.available().ready().get());
}

/// A choice lands in the state and marks the portal present.
#[test]
fn a_choice_is_answered_and_marks_the_portal_available() {
    let (_runtime, picker) = head();
    picker.apply(&Picked::Files(vec![PathBuf::from("/home/you/a.txt")]));
    assert_eq!(
        picker.state().get(),
        PickState::Answered(Picked::Files(vec![PathBuf::from("/home/you/a.txt")]))
    );
    assert!(picker.available().available().get());
    assert!(picker.available().ready().get());
}

/// A dismissal is an answer, and the portal worked: a view that rendered "cancelled" as "broken"
/// would offer a fallback nobody needs.
#[test]
fn a_dismissal_leaves_the_portal_available() {
    let (_runtime, picker) = head();
    picker.apply(&Picked::Cancelled);
    assert_eq!(picker.state().get(), PickState::Answered(Picked::Cancelled));
    assert!(picker.available().available().get());
}

/// A failure degrades the head: no portal, and the reason is carried for the app to show.
#[test]
fn a_failure_degrades_the_head() {
    let (_runtime, picker) = head();
    picker.apply(&Picked::Failed("no session bus".into()));
    assert!(!picker.available().available().get());
    assert!(picker.available().ready().get());
    assert!(matches!(
        picker.state().get(),
        PickState::Answered(Picked::Failed(_))
    ));
}

/// The shortcuts read the answer the way a view does.
#[test]
fn the_answer_offers_its_paths() {
    let one = Picked::Files(vec![PathBuf::from("/a")]);
    assert_eq!(one.file(), Some(&PathBuf::from("/a")));
    assert_eq!(one.files(), &[PathBuf::from("/a")]);

    let many = Picked::Files(vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    assert_eq!(many.file(), None, "two files is not one file");
    assert_eq!(many.files().len(), 2);

    assert!(Picked::Cancelled.files().is_empty());
    assert!(Picked::Failed("x".into()).file().is_none());
}
