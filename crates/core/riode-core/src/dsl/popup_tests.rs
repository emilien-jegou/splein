// Responsibility: Proof that `<popup>` asks the loop for one surface, once, with the placement and size it was written with.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::super::app::popup::{PopupAnchor, PopupSide};
use super::super::super::app::window::{WindowId, WindowOptions, Windows};
use super::super::super::dsl::{ChildSegment, Element, ElementNode, IntoElement};
use super::super::super::reactive::ReactiveRuntime;
use super::super::super::runtime::Engine;
use super::build;
use super::super::imports::*;
use super::super::place::Coord;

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
    let _engine = Engine::with_runtime(Rc::clone(&runtime), popup.clone(), 400, 300);

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1, "one tag, one surface");
    let ask = &asked[0];
    assert_eq!(ask.request.parent, WindowId::MAIN, "it hangs off the window it asked from");
    assert_eq!(ask.request.anchor, trigger());
    assert_eq!(ask.request.side, PopupSide::Above);
    assert_eq!(ask.request.offset, (0.0, -8.0));
    assert_eq!(ask.request.size, (240, 180));
    assert!(ask.request.grab, "a menu takes the seat unless it says `passive`");
    assert_ne!(
        ask.marker, 0,
        "the ask names the node that declared it, or the loop cannot close it on unmount"
    );
    assert!(ask.dismiss.is_none(), "nothing was asked to hear about a dismissal");
}

#[test]
fn a_rebuilt_popup_asks_for_nothing_more() {
    let (runtime, windows) = app();
    let popup = popup();
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), popup.clone(), 400, 300);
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
    let _engine = Engine::with_runtime(Rc::clone(&runtime), two, 400, 300);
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
    let _engine = Engine::with_runtime(Rc::clone(&runtime), bare, 400, 300);
    assert!(windows.take_popup_requests().is_empty());
}

#[test]
fn a_popup_asked_for_outside_an_app_asks_for_nothing() {
    // No declarations, no window id: a probe or a tool. There is no loop to ask, and that is not a
    // failure — the marker is still a marker.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let popup = popup();
    let _engine = Engine::with_runtime(Rc::clone(&runtime), popup, 400, 300);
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
    let _engine = Engine::with_runtime(Rc::clone(&runtime), tag, 400, 300);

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
    let _engine = Engine::with_runtime(Rc::clone(&runtime), tooltip, 400, 300);

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].request.grab, "a tooltip describes its anchor, it does not take it");
}

/// A runtime whose app can make no popup surface — every host until one says otherwise.
fn app_without_popups() -> (Rc<RefCell<ReactiveRuntime>>, Rc<Windows>) {
    let windows = Rc::new(Windows::new());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().set_windows(Rc::clone(&windows));
    runtime.borrow_mut().set_window_id(WindowId::MAIN);
    runtime.borrow_mut().begin_build_window();
    (runtime, windows)
}

/// One menu mounted in `runtime`, answering its node and the arena it lives in.
fn mounted(runtime: &Rc<RefCell<ReactiveRuntime>>, menu: Element) -> (TreeArena, NodeId) {
    let mut arena = TreeArena::default();
    let mut router = SubscriberRouter::new();
    let id = {
        let mut ctx = ReconcileCtx::new(runtime, &mut arena, &mut router);
        menu.reconcile(&mut ctx, None)
    };
    (arena, id)
}

/// The coordinate a box states on one axis, in points.
fn coordinate(arena: &TreeArena, id: NodeId, side: &str) -> Option<f32> {
    let insets = &arena.get(id).style.insets;
    let reading = match side {
        "left" => &insets.left,
        _ => &insets.top,
    };
    reading.as_ref().and_then(Coord::value)
}

#[test]
fn a_host_without_popups_gets_the_overlay_rather_than_nothing() {
    // The shape every host can draw: the tag's own box, placed against its anchor, out of flow, above
    // its siblings, and outside its ancestors' clips — a menu in a scrolled row is not cut in half.
    let (runtime, windows) = app_without_popups();
    let menu = build()
        .anchor(trigger())
        .w(240)
        .h(180)
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let (arena, id) = mounted(&runtime, menu);
    let node = arena.get(id);
    assert_eq!(
        node.style.position,
        Position::Fixed,
        "placed against the window, not its parent, so an ancestor's clip cannot cut it"
    );
    assert!(node.style.is_overlay, "it paints above the siblings it lands between");
    assert_eq!(node.style.width, Size::Fixed(240.0));
    assert_eq!(node.style.height, Size::Fixed(180.0));
    // `side="below"` by default: the box starts under the trigger rather than over it.
    assert_eq!(coordinate(&arena, id, "left"), Some(40.0));
    assert_eq!(coordinate(&arena, id, "top"), Some(44.0));
    assert_eq!(arena.children(id).len(), 1, "the content is this node's own child");
    assert!(
        windows.take_popup_requests().is_empty(),
        "a host that said no is not asked anyway"
    );
}

#[test]
fn the_overlay_places_each_side_from_its_own_edge() {
    // Four answers from one anchor. The surface version states the same facts to a `positioner` and
    // lets the compositor settle it; the overlay has nobody to ask, so it does the arithmetic.
    let (runtime, _windows) = app_without_popups();
    for (side, left, top) in [
        (PopupSide::Below, 40.0, 44.0),
        (PopupSide::Above, 40.0, -164.0),
        (PopupSide::Right, 160.0, 16.0),
        (PopupSide::Left, -200.0, 16.0),
    ] {
        let menu = build()
            .anchor(trigger())
            .side(side)
            .w(240)
            .h(180)
            .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
            .into_element();
        let (arena, id) = mounted(&runtime, menu);
        assert_eq!(coordinate(&arena, id, "left"), Some(left), "{side:?}");
        assert_eq!(coordinate(&arena, id, "top"), Some(top), "{side:?}");
    }
}

#[test]
fn a_centred_overlay_asks_the_layout_for_the_middle_rather_than_stating_a_number() {
    // `anchor="center"` names no coordinate, and the window's size is not something a reconcile reads,
    // so the answer is the layout's own default for the centre.
    let (runtime, _windows) = app_without_popups();
    let menu = build()
        .anchor(PopupAnchor::Centered)
        .w(240)
        .h(180)
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let (arena, id) = mounted(&runtime, menu);
    let node = arena.get(id);
    assert_eq!(node.style.anchor, Some(Anchor::Center));
    assert_eq!(coordinate(&arena, id, "left"), None, "no stated coordinate");
    assert_eq!(coordinate(&arena, id, "top"), None);
}
