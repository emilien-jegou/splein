// Responsibility: Proof that bubbling handlers do not consume — a wheel passes outward past a
// viewport with nothing to scroll, and a key keeps rising past a viewport on the focus path.

use super::event::{ClickInfo, PinchInfo, WheelInfo};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::imports::*;
use super::event::{GesturePhase, PointerButton, PointerEvent, PointerId, PointerPhase};
use super::keyboard::{KeyCode, KeyEvent};
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::new(x, y, w, h);
    node
}

/// A root box with an inner box laid over its top-left quarter.
fn nested_boxes() -> (TreeArena, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    let inner = arena.insert(box_at(0.0, 0.0, 100.0, 100.0));
    arena.set_children(root, vec![inner]);
    (arena, root, inner)
}

fn install_wheel(arena: &mut TreeArena, id: NodeId, verdict: Propagation, hits: Rc<RefCell<u32>>) {
    let handler = move |_: &WheelInfo| {
        *hits.borrow_mut() += 1;
        verdict
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        wheel: Handler::new(handler),
        ..Default::default()
    });
}

fn install_key(arena: &mut TreeArena, id: NodeId, verdict: Propagation, hits: Rc<RefCell<u32>>) {
    let handler = move |_: &KeyEvent| {
        *hits.borrow_mut() += 1;
        verdict
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        key: Handler::new(handler),
        ..Default::default()
    });
}

fn wheel_at(x: f32, y: f32) -> WheelInfo {
    WheelInfo {
        position: Point::new(x, y),
        delta_x: 0.0,
        delta_y: -40.0,
        phase: GesturePhase::Moved,
        precise: false,
        release: None,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        pressed: true,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
        repeat: false,
    }
}

#[test]
fn a_wheel_with_nothing_to_scroll_reaches_the_viewport_behind_it() {
    // The bug this pins: the walk stopped at the first node that merely *declared* a wheel slot, so
    // a nested viewport with no range of its own disabled the page around it.
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    let root_hits = Rc::new(RefCell::new(0));
    install_wheel(&mut arena, root, Propagation::Bubble, Rc::clone(&root_hits));
    install_wheel(&mut arena, inner, Propagation::Bubble, Rc::clone(&inner_hits));

    let mut router = PointerRouter::new();
    let handled = router.dispatch_wheel(&mut arena, root, &wheel_at(50.0, 50.0));

    assert_eq!(*inner_hits.borrow(), 1, "the viewport under the pointer goes first");
    assert_eq!(
        *root_hits.borrow(),
        1,
        "it bubbled, so the enclosing viewport still scrolls"
    );
    assert!(!handled, "nobody consumed the wheel");
}

#[test]
fn a_wheel_that_is_consumed_stops_at_the_viewport_that_used_it() {
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    let root_hits = Rc::new(RefCell::new(0));
    install_wheel(&mut arena, root, Propagation::Bubble, Rc::clone(&root_hits));
    install_wheel(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));

    let mut router = PointerRouter::new();
    let handled = router.dispatch_wheel(&mut arena, root, &wheel_at(50.0, 50.0));

    assert_eq!(*inner_hits.borrow(), 1);
    assert_eq!(*root_hits.borrow(), 0, "Stop means the ancestor never sees it");
    assert!(handled);
}

#[test]
fn a_key_that_bubbles_keeps_rising_past_a_scroller() {
    // A scroll viewport on the focus path used to swallow every key by virtue of having a key slot:
    // Ctrl+C, typing, and any app shortcut below it died. Bubbling now continues the walk.
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    let root_hits = Rc::new(RefCell::new(0));
    install_key(&mut arena, root, Propagation::Bubble, Rc::clone(&root_hits));
    install_key(&mut arena, inner, Propagation::Bubble, Rc::clone(&inner_hits));

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    let handled = router.dispatch_key(&mut arena, root, &press(KeyCode::Char('c')));

    assert_eq!(*inner_hits.borrow(), 1, "the focus owner is asked first");
    assert_eq!(*root_hits.borrow(), 1, "an unhandled key still reaches the root layer");
    assert!(!handled, "no handler consumed it, so editing and shortcuts may run");
}

#[test]
fn a_key_that_is_consumed_ends_the_walk() {
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    let root_hits = Rc::new(RefCell::new(0));
    install_key(&mut arena, root, Propagation::Bubble, Rc::clone(&root_hits));
    install_key(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    let handled = router.dispatch_key(&mut arena, root, &press(KeyCode::Down));

    assert_eq!(*inner_hits.borrow(), 1);
    assert_eq!(*root_hits.borrow(), 0, "a scrolled key does not also reach the app layer");
    assert!(handled);
}

#[test]
fn a_typed_listener_claims_a_key_before_the_handler_chain() {
    // The typed walk runs first, which is what makes a subscription an interceptor rather than an
    // eavesdropper: an ancestor can take a key before any `on:key` on the focus path sees it.
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    install_key(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));
    let listeners = TypedListeners::default();
    listeners.on::<KeyEvent>(|_| Propagation::Stop);
    arena.get_mut(root).state.input.typed = listeners;

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    let handled = router.dispatch_key(&mut arena, root, &press(KeyCode::Down));

    assert!(handled, "a claimed key is handled");
    assert_eq!(
        *inner_hits.borrow(),
        0,
        "the typed listener on the ancestor ran first and claimed it"
    );
}

#[test]
fn a_bubbling_typed_listener_leaves_the_key_to_the_handler() {
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    install_key(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));
    let listeners = TypedListeners::default();
    listeners.on::<KeyEvent>(|_| Propagation::Bubble);
    arena.get_mut(root).state.input.typed = listeners;

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    let handled = router.dispatch_key(&mut arena, root, &press(KeyCode::Down));

    assert!(handled);
    assert_eq!(*inner_hits.borrow(), 1, "observing is not claiming");
}

/// Installs a typed listener for `T` on `id` and returns its hit counter.
fn install_typed<T: 'static>(
    arena: &mut TreeArena,
    id: NodeId,
    verdict: Propagation,
) -> Rc<RefCell<u32>> {
    let hits = Rc::new(RefCell::new(0));
    let counter = Rc::clone(&hits);
    let listeners = TypedListeners::default();
    listeners.on::<T>(move |_: &T| {
        *counter.borrow_mut() += 1;
        verdict
    });
    arena.get_mut(id).state.input.typed = listeners;
    hits
}

#[test]
fn a_typed_wheel_listener_claims_the_wheel() {
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    install_wheel(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));
    let typed = install_typed::<WheelInfo>(&mut arena, root, Propagation::Stop);

    let mut router = PointerRouter::new();
    let handled = router.dispatch_wheel(&mut arena, root, &wheel_at(50.0, 50.0));

    assert!(handled, "a claimed wheel is handled");
    assert_eq!(*typed.borrow(), 1, "the listener saw it");
    assert_eq!(
        *inner_hits.borrow(),
        0,
        "and the wheel slot never ran: the typed walk goes first"
    );
}

#[test]
fn a_typed_pointer_listener_claims_the_press() {
    let (mut arena, root, inner) = nested_boxes();
    let down_hits = Rc::new(RefCell::new(0));
    let handler = {
        let down_hits = Rc::clone(&down_hits);
        move |_: &PointerEvent| {
            *down_hits.borrow_mut() += 1;
            Propagation::Bubble
        }
    };
    arena.get_mut(inner).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(handler),
        ..Default::default()
    });
    let typed = install_typed::<PointerEvent>(&mut arena, root, Propagation::Stop);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_at(50.0, 50.0));

    assert_eq!(*typed.borrow(), 1, "the typed listener saw the press");
    assert_eq!(
        *down_hits.borrow(),
        0,
        "the `pointer_down` slot never ran"
    );
}

#[test]
fn a_bubbling_typed_pointer_listener_leaves_the_press_to_the_slot() {
    let (mut arena, root, inner) = nested_boxes();
    let down_hits = Rc::new(RefCell::new(0));
    let handler = {
        let down_hits = Rc::clone(&down_hits);
        move |_: &PointerEvent| {
            *down_hits.borrow_mut() += 1;
            Propagation::Bubble
        }
    };
    arena.get_mut(inner).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(handler),
        ..Default::default()
    });
    install_typed::<PointerEvent>(&mut arena, root, Propagation::Bubble);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_at(50.0, 50.0));

    assert_eq!(*down_hits.borrow(), 1, "observing is not claiming");
}

fn press_at(x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase: PointerPhase::Down,
        id: super::event::PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}
