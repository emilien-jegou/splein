// Responsibility: Proof that `<popup>` draws itself — where its box goes, and the full-window box a
// press outside lands on — when the host has no popup surface to give it.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::super::app::popup::{PopupAnchor, PopupSide};
use super::super::super::app::window::{WindowId, Windows};
use super::super::super::dsl::{ChildSegment, Element, IntoElement};
use super::super::super::reactive::ReactiveRuntime;
use super::super::imports::*;
use super::super::place::Coord;
use super::super::popup::build;

fn trigger() -> PopupAnchor {
    PopupAnchor::Rect {
        x: 40.0,
        y: 16.0,
        w: 120.0,
        h: 28.0,
    }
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
    assert!(
        node.style.is_overlay,
        "it paints above the siblings it lands between"
    );
    assert_eq!(node.style.width, Size::Fixed(240.0));
    assert_eq!(node.style.height, Size::Fixed(180.0));
    // `side="below"` by default: the box starts under the trigger rather than over it.
    assert_eq!(coordinate(&arena, id, "left"), Some(40.0));
    assert_eq!(coordinate(&arena, id, "top"), Some(44.0));
    assert_eq!(
        arena.children(id).len(),
        1,
        "the content is this node's own child"
    );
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

/// A press at the window origin — nothing here reads a position, which is the point: the backdrop
/// dismisses because the press *did not land on the popup*, and that was decided by hit testing.
fn press() -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position: crate::foundation::Point::default(),
        button: crate::input::PointerButton::Primary,
        phase: PointerPhase::Down,
        id: crate::input::PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// One menu over a host with no popup path, with `dismiss=` wired to a flag.
fn dismissible(passive: bool) -> (TreeArena, NodeId, Rc<std::cell::Cell<bool>>) {
    let heard = Rc::new(std::cell::Cell::new(false));
    let flag = Rc::clone(&heard);
    let mut menu = build()
        .anchor(trigger())
        .w(240)
        .h(180)
        .dismiss(move || flag.set(true))
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])]);
    if passive {
        menu = menu.passive();
    }
    let (runtime, _windows) = app_without_popups();
    let (arena, id) = mounted(&runtime, menu.into_element());
    (arena, id, heard)
}

#[test]
fn a_dismissible_overlay_puts_a_backdrop_under_its_content() {
    // The compositor's grab, spelled as a box: the whole window, no paint, and a press that runs the
    // app's `dismiss=` and then claims the event so the page underneath does not also act on it.
    let (arena, id, heard) = dismissible(false);
    let children = arena.children(id);
    assert_eq!(children.len(), 2, "the backdrop, then the content");
    let backdrop = arena.get(children[0]);
    assert_eq!(backdrop.style.position, Position::Fixed);
    assert_eq!(
        backdrop.style.z_index.level(),
        -1,
        "under its own menu: a `fixed` child paints after its parent's flow content otherwise"
    );
    assert!(
        !backdrop.style.is_overlay,
        "and `is_overlay` would lift it back over the content — `paint_layer` takes the max"
    );
    assert_eq!(backdrop.style.width, Size::Fill { weight: 1 });
    assert_eq!(backdrop.style.height, Size::Fill { weight: 1 });
    assert_eq!(
        arena.get(children[1]).style.position,
        Position::Flow,
        "the content is still laid out inside the popup's own box"
    );

    let handlers = backdrop
        .state
        .input
        .handlers
        .get()
        .expect("the backdrop declares a press");
    let handler = handlers.pointer_down.clone();
    assert!(handler.is_some(), "there is a press for it to answer");
    assert!(!heard.get());
    assert_eq!(
        handler.invoke(&press()),
        Propagation::Stop,
        "the grab claims it"
    );
    assert!(heard.get(), "and the app hears about it");
}

#[test]
fn a_tooltip_has_no_backdrop_to_swallow_the_pointer() {
    // `passive` is the whole difference between a menu and a tooltip: a tooltip describes something
    // the pointer is over, so a box swallowing the next press would be the bug, not the feature.
    let (arena, id, _heard) = dismissible(true);
    assert_eq!(arena.children(id).len(), 1);
}

#[test]
fn a_menu_that_cannot_be_dismissed_has_nothing_to_dismiss_it() {
    // No `dismiss=` means the app never asked to hear about an outside press, so a backdrop would be
    // a box that swallows a click and does nothing with it.
    let (runtime, _windows) = app_without_popups();
    let menu = build()
        .anchor(trigger())
        .w(240)
        .h(180)
        .child_segments(vec![ChildSegment::Static(vec![Element::empty()])])
        .into_element();
    let (arena, id) = mounted(&runtime, menu);
    assert_eq!(arena.children(id).len(), 1);
}
