// Responsibility: Proof that the runner's drag state reaches the signal a view holds.

//! Two halves meet here and neither is visible from the other side: the runner hears the window's
//! `HoveredFile` / `DroppedFile` events, and a view reads a signal. In between is one runtime slot,
//! and a slot nobody writes is a drop zone that never lights up — the failure mode is silence, which
//! is exactly what a test has to rule out.
//!
//! The multi-file case is the one worth pinning: the platform reports a drop as one event per path
//! with no terminator, so "these four files" is only a fact once the runner has folded them.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::super::input::FileDrop;
use super::super::super::reactive::{Cx, Signal};
use super::Engine;

/// A headless engine with an empty tree, plus the signal `use_file_drop()` would have handed a view.
fn engine_and_view() -> (Engine, Signal<FileDrop>) {
    let mut engine = Engine::headless(120, 80);
    engine.mount(super::super::super::dsl::Element::empty());
    let runtime: Rc<RefCell<super::super::super::reactive::ReactiveRuntime>> = engine.runtime();
    let cx = Cx::new(runtime);
    let signal = cx.file_drop();
    (engine, signal)
}

#[test]
fn a_drag_published_by_the_runner_reaches_the_view() {
    let (engine, view) = engine_and_view();
    assert!(!view.get().is_hovering(), "nothing is dragging at boot");

    let mut hover = FileDrop::empty();
    hover.hover_over("/tmp/report.pdf".into());
    engine.publish_file_drop(hover);

    assert!(
        view.get().is_hovering(),
        "a drop zone has to be able to light up"
    );
    assert_eq!(
        view.get().hovering(),
        Some(std::path::Path::new("/tmp/report.pdf")),
        "the label beside the highlight names the file the platform named"
    );
}

#[test]
fn one_gesture_of_several_files_lands_as_one_list() {
    let (engine, view) = engine_and_view();

    let mut hover = FileDrop::empty();
    hover.hover_over("/tmp/a.png".into());
    engine.publish_file_drop(hover);

    let mut landed = FileDrop::empty();
    landed.land(vec!["/tmp/a.png".into(), "/tmp/b.png".into()]);
    engine.publish_file_drop(landed);

    assert!(!view.get().is_hovering(), "a drop ends the drag");
    assert_eq!(
        view.get().dropped().len(),
        2,
        "the view sees the whole gesture, not its last event"
    );
}

#[test]
fn a_second_publish_replaces_the_delivery_rather_than_appending_to_it() {
    let (engine, view) = engine_and_view();
    let mut first = FileDrop::empty();
    first.land(vec!["/tmp/a.png".into()]);
    engine.publish_file_drop(first);
    let mut second = FileDrop::empty();
    second.land(vec!["/tmp/b.png".into()]);
    engine.publish_file_drop(second);

    assert_eq!(
        view.get().dropped(),
        [std::path::PathBuf::from("/tmp/b.png")],
        "a delivery is the last drop, like a clipboard is the last copy"
    );
}
