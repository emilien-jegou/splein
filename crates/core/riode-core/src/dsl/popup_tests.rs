// Responsibility: Proof that `<popup>` asks the loop for one surface, once, with the placement and size it was written with.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::super::app::popup::{PopupAnchor, PopupSide};
use super::super::super::app::window::{WindowId, WindowOptions, Windows};
use super::super::super::dsl::{ChildSegment, Element, IntoElement};
use super::super::super::reactive::ReactiveRuntime;
use super::super::super::runtime::Engine;
use super::super::imports::*;
use super::super::place::Coord;
use super::build;

/// A runtime that looks like an app's main window: declarations published, a window id, no surface.
fn app() -> (Rc<RefCell<ReactiveRuntime>>, Rc<Windows>) {
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Main", 800, 600),
        Rc::new(Element::empty),
    );
    // These probes are about the surface path, so their host is one that makes surfaces. A host that
    // does not is told apart below, and its popup is the overlay instead.
    windows.set_popup_surfaces(true);
    let windows = Rc::new(windows);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().set_windows(Rc::clone(&windows));
    runtime.borrow_mut().set_window_id(WindowId::MAIN);
    (runtime, windows)
}

fn trigger() -> PopupAnchor {
    PopupAnchor::Rect {
        x: 40.0,
        y: 16.0,
        w: 120.0,
        h: 28.0,
    }
}

fn popup() -> Element {
    build()
        .anchor(trigger())
        .side("above")
        .shift((0.0, -8.0))
        .w(240)
        .h(180)
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element()
}

#[test]
fn a_popup_asks_for_one_surface_with_the_placement_it_was_written_with() {
    let (runtime, windows) = app();
    let popup = popup();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(popup.clone())
        .width(400)
        .height(300)
        .call();

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1, "one tag, one surface");
    let ask = &asked[0];
    assert_eq!(
        ask.request.parent,
        WindowId::MAIN,
        "it hangs off the window it asked from"
    );
    assert_eq!(ask.request.anchor, trigger());
    assert_eq!(ask.request.side, PopupSide::Above);
    assert_eq!(ask.request.offset, (0.0, -8.0));
    assert_eq!(ask.request.size, (240, 180));
    assert!(
        ask.request.grab,
        "a menu takes the seat unless it says `passive`"
    );
    assert_ne!(
        ask.marker, 0,
        "the ask names the node that declared it, or the loop cannot close it on unmount"
    );
    assert!(
        ask.dismiss.is_none(),
        "nothing was asked to hear about a dismissal"
    );
}

#[test]
fn a_rebuilt_popup_asks_for_nothing_more() {
    let (runtime, windows) = app();
    let popup = popup();
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(popup.clone())
        .width(400)
        .height(300)
        .call();
    windows.take_popup_requests();

    // The enclosing component re-runs: the marker is found again, so the surface is already up and
    // the content it shows belongs to its own engine from here on.
    engine.mount(popup);
    assert!(
        windows.take_popup_requests().is_empty(),
        "a rebuild found the marker it had already asked for"
    );
}

#[test]
fn a_popup_that_is_not_one_box_asks_for_nothing() {
    let (runtime, windows) = app();
    let two = build()
        .anchor(trigger())
        .w(240)
        .h(180)
        .child_segments(vec![ChildSegment::Static(vec![
            Element::empty(),
            Element::empty(),
        ])])
        .into_element();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(two)
        .width(400)
        .height(300)
        .call();
    assert!(
        windows.take_popup_requests().is_empty(),
        "a surface is one rectangle, so it needs one box or none is asked for"
    );
}

#[test]
fn a_popup_without_a_size_or_an_anchor_asks_for_nothing() {
    let (runtime, windows) = app();
    let bare = build()
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(bare)
        .width(400)
        .height(300)
        .call();
    assert!(windows.take_popup_requests().is_empty());
}

#[test]
fn a_popup_asked_for_outside_an_app_asks_for_nothing() {
    // No declarations, no window id: a probe or a tool. There is no loop to ask, and that is not a
    // failure — the marker is still a marker.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let popup = popup();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(popup)
        .width(400)
        .height(300)
        .call();
    assert!(runtime.borrow().windows().is_none());
}

#[test]
fn a_popup_can_ask_to_hear_about_its_own_dismissal() {
    let (runtime, windows) = app();
    let heard = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = std::rc::Rc::clone(&heard);
    let tag = build()
        .anchor(trigger())
        .w(240)
        .h(180)
        .dismiss(move || flag.set(true))
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(tag)
        .width(400)
        .height(300)
        .call();

    let asked = windows.take_popup_requests();
    let dismiss = asked[0].dismiss.as_ref().expect("the app asked to be told");
    assert!(!heard.get(), "asking is not hearing");
    dismiss();
    assert!(heard.get(), "the ask carries the app's own callback");
}

#[test]
fn a_passive_popup_does_not_grab_the_seat() {
    let (runtime, windows) = app();
    let tooltip = build()
        .anchor(PopupAnchor::Point { x: 12.0, y: 34.0 })
        .w(90)
        .h(24)
        .passive()
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(tooltip)
        .width(400)
        .height(300)
        .call();

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1);
    assert!(
        !asked[0].request.grab,
        "a tooltip describes its anchor, it does not take it"
    );
}
