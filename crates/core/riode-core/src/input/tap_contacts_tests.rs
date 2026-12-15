// Responsibility: Proof that a tap is a tap whatever the finger count — one click event, named by
// `contacts`, counted by the same burst a mouse click uses.

use super::event::{ClickInfo, PointerButton, PointerEvent, PointerId, PointerPhase};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers};
use super::imports::*;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    node
}

/// One box, big enough for two fingers to land inside it.
fn card() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    (arena, root)
}

fn event(id: u32, phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Touch,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase,
        id: PointerId(id),
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

fn install_click(arena: &mut TreeArena, id: NodeId, seen: Rc<RefCell<Vec<ClickInfo>>>) {
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {}),
        click: Handler::new(move |info: &ClickInfo| {
            seen.borrow_mut().push(*info);
        }),
        ..Default::default()
    });
}

/// A two-finger tap: both fingers down, both up, nothing moved.
fn two_finger_tap(router: &mut PointerRouter, arena: &mut TreeArena, root: NodeId) {
    router.dispatch(arena, root, &event(0, PointerPhase::Down, 80.0, 100.0));
    router.dispatch(arena, root, &event(1, PointerPhase::Down, 120.0, 100.0));
    router.dispatch(arena, root, &event(1, PointerPhase::Up, 120.0, 100.0));
    router.dispatch(arena, root, &event(0, PointerPhase::Up, 80.0, 100.0));
}

#[test]
fn a_two_finger_tap_is_a_click_with_two_contacts() {
    // The event every trackpad user expects from a two-finger tap, and the one macOS calls smart
    // zoom once it repeats. It used to be nothing at all: a second contact disarmed the click and
    // the press then reported a release that fired no click.
    let (mut arena, root) = card();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    two_finger_tap(&mut router, &mut arena, root);

    let clicks = seen.borrow().clone();
    assert_eq!(clicks.len(), 1, "one tap, one click: {clicks:?}");
    assert_eq!(clicks[0].click_count, 1);
    assert_eq!(
        clicks[0].contacts, 2,
        "and it says how many fingers made it"
    );
}

#[test]
fn a_two_finger_double_tap_counts_two_in_the_burst() {
    // macOS's smart zoom, without a prop of its own: the burst machinery already counts, so all it
    // needed was the finger count to read it by.
    let (mut arena, root) = card();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    two_finger_tap(&mut router, &mut arena, root);
    router.advance_clock(0.05);
    two_finger_tap(&mut router, &mut arena, root);

    let clicks = seen.borrow().clone();
    assert_eq!(clicks.len(), 2, "{clicks:?}");
    assert_eq!((clicks[1].click_count, clicks[1].contacts), (2, 2));
}

#[test]
fn a_two_finger_gesture_that_moved_is_not_a_tap() {
    // A pinch, a pan or a twist is a gesture, and a gesture that ends has never been a click. The
    // slop is what separates the two, so this is the half that keeps `on:click` from firing at the
    // end of every zoom.
    let (mut arena, root) = card();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(0, PointerPhase::Down, 80.0, 100.0));
    router.dispatch(
        &mut arena,
        root,
        &event(1, PointerPhase::Down, 120.0, 100.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(1, PointerPhase::Drag, 170.0, 100.0),
    );
    router.dispatch(&mut arena, root, &event(1, PointerPhase::Up, 170.0, 100.0));
    router.dispatch(&mut arena, root, &event(0, PointerPhase::Up, 80.0, 100.0));

    assert!(seen.borrow().is_empty(), "a pinch is not a click");
}

#[test]
fn a_three_finger_tap_reports_three() {
    // A third finger cannot change the geometry of the first two, so it is ignored for the pinch —
    // but it is not ignored for the *name* of the tap, which is the whole point of `contacts`.
    let (mut arena, root) = card();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(0, PointerPhase::Down, 60.0, 100.0));
    router.dispatch(
        &mut arena,
        root,
        &event(1, PointerPhase::Down, 100.0, 100.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(2, PointerPhase::Down, 140.0, 100.0),
    );
    router.dispatch(&mut arena, root, &event(2, PointerPhase::Up, 140.0, 100.0));
    router.dispatch(&mut arena, root, &event(1, PointerPhase::Up, 100.0, 100.0));
    router.dispatch(&mut arena, root, &event(0, PointerPhase::Up, 60.0, 100.0));

    let clicks = seen.borrow().clone();
    assert_eq!(clicks.len(), 1, "{clicks:?}");
    assert_eq!(clicks[0].contacts, 3);
}

#[test]
fn a_mouse_double_click_still_reports_one_contact() {
    // The existing reading, unchanged: this is what every `click_count == 2` in the wild means, and
    // widening `ClickInfo` must not widen *that*.
    let (mut arena, root) = card();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    for _ in 0..2 {
        router.dispatch(&mut arena, root, &event(0, PointerPhase::Down, 30.0, 30.0));
        router.dispatch(&mut arena, root, &event(0, PointerPhase::Up, 30.0, 30.0));
        router.advance_clock(0.05);
    }

    let clicks = seen.borrow().clone();
    assert_eq!(clicks.len(), 2, "{clicks:?}");
    assert_eq!((clicks[1].click_count, clicks[1].contacts), (2, 1));
}
