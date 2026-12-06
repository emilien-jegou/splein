// Responsibility: Proof that a gesture is routed where it belongs — a pinch to the
// common ancestor of its contacts, a swipe to whoever started it — and is never
// also a click.

use super::event::{
    CancelInfo, ClickInfo, ContextInfo, GesturePhase, PinchInfo, PointerButton, PointerEvent,
    PointerId, PointerPhase, SwipeInfo,
};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers};
use super::imports::*;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::new(x, y, w, h);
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

fn install_pinch(arena: &mut TreeArena, id: NodeId, hits: Rc<RefCell<Vec<PinchInfo>>>) {
    let handler = move |info: &PinchInfo| {
        hits.borrow_mut().push(*info);
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pinch: Handler::new(handler),
        ..Default::default()
    });
}

fn install_press_and_click(arena: &mut TreeArena, id: NodeId, clicks: Rc<RefCell<u32>>) {
    let pointer_down = move |_: &PointerEvent| {};
    let click = move |_: &ClickInfo| {
        *clicks.borrow_mut() += 1;
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(pointer_down),
        click: Handler::new(click),
        ..Default::default()
    });
}

#[test]
fn two_fingers_on_two_rows_pinch_their_common_ancestor() {
    // A pinch whose fingers land on two rows is a pinch of the *list*: choosing
    // either row would be arbitrary, and neither row declared the gesture.
    let (mut arena, root, left, right) = two_rows();
    let pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let clicks = Rc::new(RefCell::new(0));
    install_pinch(&mut arena, root, Rc::clone(&pinches));
    install_press_and_click(&mut arena, left, Rc::clone(&clicks));
    install_press_and_click(&mut arena, right, Rc::clone(&clicks));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 50.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Down, 150.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Drag, 190.0, 100.0));

    let seen = pinches.borrow().clone();
    assert_eq!(seen.len(), 2, "started and moved: {seen:?}");
    assert_eq!(seen[0].phase, GesturePhase::Started);
    assert_eq!(seen[0].position, Point::new(100.0, 100.0));
    assert_eq!(seen[1].phase, GesturePhase::Moved);
    assert!(seen[1].scale > 1.0, "the contacts spread: {}", seen[1].scale);

    // Both fingers lift: the press is spoken for, so no click is delivered.
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Up, 190.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Up, 50.0, 100.0));
    assert_eq!(*clicks.borrow(), 0, "a pinch is not a click");
    assert_eq!(
        pinches.borrow().last().map(|i| i.phase),
        Some(GesturePhase::Ended),
    );
}

#[test]
fn a_gesture_belongs_to_where_it_started_and_bubbles_from_there() {
    // Two fingers inside one row: the row owns the gesture, and the list above it
    // still hears it (a bubble, like every other event).
    let (mut arena, root, left, right) = two_rows();
    let root_pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let row_pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_pinch(&mut arena, root, Rc::clone(&root_pinches));
    install_pinch(&mut arena, left, Rc::clone(&row_pinches));
    install_press_and_click(&mut arena, right, Rc::new(RefCell::new(0)));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 20.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Down, 80.0, 100.0));

    assert_eq!(row_pinches.borrow().len(), 1, "the row under both fingers goes first");
    assert_eq!(root_pinches.borrow().len(), 1, "and the list still hears it");

    // Two fingers split across two rows: neither row owns it, so only the list
    // that contains them both does.
    let (mut arena, root, left, right) = two_rows();
    let root_pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let row_pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_pinch(&mut arena, root, Rc::clone(&root_pinches));
    install_pinch(&mut arena, left, Rc::clone(&row_pinches));
    install_press_and_click(&mut arena, left, Rc::new(RefCell::new(0)));
    install_press_and_click(&mut arena, right, Rc::new(RefCell::new(0)));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 50.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Down, 150.0, 100.0));

    assert_eq!(row_pinches.borrow().len(), 0, "a split gesture is nobody's row");
    assert_eq!(root_pinches.borrow().len(), 1, "it belongs to the ancestor");
}

fn install_swipe(arena: &mut TreeArena, id: NodeId, hits: Rc<RefCell<Vec<SwipeInfo>>>) {
    let handler = move |info: &SwipeInfo| {
        hits.borrow_mut().push(*info);
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {}),
        swipe: Handler::new(handler),
        ..Default::default()
    });
}

#[test]
fn a_flick_fires_one_swipe_and_a_slow_drag_fires_none() {
    let (mut arena, root, _left, _right) = two_rows();
    let swipes: Rc<RefCell<Vec<SwipeInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_swipe(&mut arena, root, Rc::clone(&swipes));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 20.0, 100.0));
    // 200 px in 0.02 s, in steps: 10 000 px/s, unmistakably thrown.
    router.advance_clock(0.02);
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Drag, 120.0, 100.0));
    router.advance_clock(0.02);
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Drag, 220.0, 100.0));
    router.advance_clock(0.02);
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Up, 220.0, 100.0));

    let seen = swipes.borrow().clone();
    assert_eq!(seen.len(), 1, "one throw, one swipe: {seen:?}");
    assert_eq!(seen[0].direction, super::event::SwipeDirection::Right);
    assert_eq!(seen[0].contacts, 1);

    // The same travel, slowly, is a drag that lands where it was put.
    swipes.borrow_mut().clear();
    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 20.0, 100.0));
    for _ in 0..20 {
        router.advance_clock(0.1);
        router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Drag, 40.0, 100.0));
    }
    router.advance_clock(0.1);
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Up, 40.0, 100.0));
    assert!(swipes.borrow().is_empty(), "a slow drag is not a swipe");
}

fn install_cancel(arena: &mut TreeArena, id: NodeId, hits: Rc<RefCell<Vec<CancelInfo>>>) {
    let handler = move |info: &CancelInfo| {
        hits.borrow_mut().push(*info);
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {}),
        pointer_cancel: Handler::new(handler),
        ..Default::default()
    });
}

#[test]
fn an_abandoned_drag_is_reported_to_the_chain_that_held_it() {
    let (mut arena, root, _left, _right) = two_rows();
    let cancels: Rc<RefCell<Vec<CancelInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_cancel(&mut arena, root, Rc::clone(&cancels));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 30.0, 100.0));
    router.advance_clock(0.02);
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Drag, 30.0, 140.0));

    let handled = router.cancel_gesture(&mut arena);
    let seen = cancels.borrow().clone();
    assert!(handled, "somebody heard it");
    assert_eq!(seen.len(), 1, "one report for one abandoned gesture");
    assert_eq!(seen[0].position, Point::new(30.0, 140.0));
    assert!(!router.is_dragging(), "and the drag is gone");
}

#[test]
fn an_abandoned_pinch_reports_its_cancellation_before_the_press() {
    let (mut arena, root, left, right) = two_rows();
    let pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let cancels: Rc<RefCell<Vec<CancelInfo>>> = Rc::new(RefCell::new(Vec::new()));
    // One store per node: a second `install_*` on the same node would replace the
    // handlers the first one set, which is exactly the bug this test would hide.
    {
        let pinch_hits = Rc::clone(&pinches);
        let cancel_hits = Rc::clone(&cancels);
        arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
            pinch: Handler::new(move |info: &PinchInfo| pinch_hits.borrow_mut().push(*info)),
            pointer_cancel: Handler::new(move |info: &CancelInfo| {
                cancel_hits.borrow_mut().push(*info)
            }),
            ..Default::default()
        });
    }
    install_press_and_click(&mut arena, left, Rc::new(RefCell::new(0)));
    install_press_and_click(&mut arena, right, Rc::new(RefCell::new(0)));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 50.0, 100.0));
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Down, 150.0, 100.0));

    router.cancel_gesture(&mut arena);
    assert_eq!(
        pinches.borrow().last().map(|info| info.phase),
        Some(GesturePhase::Cancelled),
        "the geometry handler learns its gesture was taken away",
    );
    assert_eq!(cancels.borrow().len(), 1, "and so does the press");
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
    router.dispatch(&mut arena, root, &press_event(1, PointerPhase::Down, 40.0, 60.0));
    assert_eq!(menus.borrow().len(), 1, "no double-fire inside a held button");

    // A primary press never opens a menu.
    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_event(0, PointerPhase::Down, 40.0, 60.0));
    assert_eq!(menus.borrow().len(), 1, "the primary button is not the menu button");
}
