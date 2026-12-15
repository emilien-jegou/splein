// Responsibility: Proof that the press-shaped gestures are named events — a held
// press, and the secondary press a menu opens on.

use super::event::{
    ContextInfo, LongPressInfo, PointerButton, PointerEvent, PointerId, PointerPhase,
};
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

/// A root box with two rows in it, side by side.
fn two_rows() -> (TreeArena, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    let left = arena.insert(box_at(0.0, 0.0, 100.0, 200.0));
    let right = arena.insert(box_at(100.0, 0.0, 100.0, 200.0));
    arena.set_children(root, vec![left, right]);
    (arena, root, left, right)
}

fn press_event(id: u32, phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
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

#[test]
fn a_secondary_press_opens_one_menu_and_a_primary_press_none() {
    let (mut arena, root, _left, _right) = two_rows();
    let menus: Rc<RefCell<Vec<ContextInfo>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let hits = Rc::clone(&menus);
        arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
            pointer_down: Handler::new(move |_: &PointerEvent| {}),
            context_menu: Handler::new(move |info: &ContextInfo| hits.borrow_mut().push(*info)),
            ..Default::default()
        });
    }

    let mut router = PointerRouter::new();
    let mut secondary = press_event(0, PointerPhase::Down, 40.0, 60.0);
    secondary.button = PointerButton::Secondary;
    router.dispatch(&mut arena, root, &secondary);
    assert_eq!(menus.borrow().len(), 1, "one press, one menu");
    assert_eq!(menus.borrow()[0].position, Point::new(40.0, 60.0));

    // A press while the secondary button is still held is not a new press.
    router.dispatch(
        &mut arena,
        root,
        &press_event(1, PointerPhase::Down, 40.0, 60.0),
    );
    assert_eq!(
        menus.borrow().len(),
        1,
        "no double-fire inside a held button"
    );

    // A primary press never opens a menu.
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 40.0, 60.0),
    );
    assert_eq!(
        menus.borrow().len(),
        1,
        "the primary button is not the menu button"
    );
}

#[test]
fn a_press_held_still_fires_one_long_press_and_a_dragged_one_none() {
    let (mut arena, root, _left, _right) = two_rows();
    let holds: Rc<RefCell<Vec<LongPressInfo>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let hits = Rc::clone(&holds);
        arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
            pointer_down: Handler::new(move |_: &PointerEvent| {}),
            long_press: Handler::new(move |info: &LongPressInfo| hits.borrow_mut().push(*info)),
            ..Default::default()
        });
    }

    // Nothing before the threshold.
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 30.0, 90.0),
    );
    router.advance_clock(0.2);
    assert!(!router.poll_long_press(&mut arena), "0.2 s is not a hold");
    assert!(holds.borrow().is_empty());

    // Past it, once — and only once, however many frames pass.
    router.advance_clock(0.4);
    assert!(router.poll_long_press(&mut arena), "0.6 s is a hold");
    router.advance_clock(1.0);
    assert!(!router.poll_long_press(&mut arena), "a hold fires once");
    let seen = holds.borrow().clone();
    assert_eq!(seen.len(), 1, "one press, one hold");
    assert_eq!(seen[0].position, Point::new(30.0, 90.0));
    assert!(
        (seen[0].duration - 0.6).abs() < 1e-4,
        "duration {}",
        seen[0].duration
    );

    // A press that moves past the drag threshold is a drag, not a hold.
    holds.borrow_mut().clear();
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 30.0, 90.0),
    );
    router.advance_clock(0.05);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Drag, 90.0, 90.0),
    );
    router.advance_clock(1.0);
    assert!(
        !router.poll_long_press(&mut arena),
        "a drag disarms the hold"
    );
    assert!(holds.borrow().is_empty());

    // And a release before the threshold disarms it too.
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 30.0, 90.0),
    );
    router.advance_clock(0.1);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Up, 30.0, 90.0),
    );
    router.advance_clock(1.0);
    assert!(
        !router.poll_long_press(&mut arena),
        "a release disarms the hold"
    );
    assert!(holds.borrow().is_empty());
}
