// Responsibility: Proof that the two ends of a key press are two different events — a press walks
// to `key`, a release walks to `key-up`, and neither runs the other's path.

use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::imports::*;
use super::keyboard::{KeyCode, KeyEvent};
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    node
}

/// A root box with an inner box, so a walk has somewhere to bubble to.
fn nested_boxes() -> (TreeArena, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    let inner = arena.insert(box_at(0.0, 0.0, 100.0, 100.0));
    arena.set_children(root, vec![inner]);
    (arena, root, inner)
}

/// Installs a `key` and a `key-up` handler on `id`, counting each separately.
fn install_both(arena: &mut TreeArena, id: NodeId) -> (Rc<RefCell<u32>>, Rc<RefCell<u32>>) {
    let down = Rc::new(RefCell::new(0));
    let up = Rc::new(RefCell::new(0));
    let down_hits = Rc::clone(&down);
    let up_hits = Rc::clone(&up);
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        key: Handler::new(move |_: &KeyEvent| {
            *down_hits.borrow_mut() += 1;
            Propagation::Bubble
        }),
        key_up: Handler::new(move |_: &KeyEvent| {
            *up_hits.borrow_mut() += 1;
            Propagation::Bubble
        }),
        ..Default::default()
    });
    (down, up)
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code)
}

#[test]
fn a_press_goes_to_key_and_a_release_goes_to_key_up() {
    // The bug this pins: forwarding only the press made "the key is still held" unwritable, and the
    // obvious fix (one handler, a flag) runs every existing handler twice per physical press.
    let (mut arena, root, inner) = nested_boxes();
    let (down, up) = install_both(&mut arena, inner);

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    router.dispatch_key(&mut arena, root, &press(KeyCode::Tab));
    assert_eq!((*down.borrow(), *up.borrow()), (1, 0), "a press is a press");

    router.dispatch_key(&mut arena, root, &press(KeyCode::Tab).released());
    assert_eq!(
        (*down.borrow(), *up.borrow()),
        (1, 1),
        "the release lands on the other slot, not a second time on the first"
    );
}

#[test]
fn a_release_bubbles_like_a_press() {
    let (mut arena, root, inner) = nested_boxes();
    let (_, inner_up) = install_both(&mut arena, inner);
    let (_, root_up) = install_both(&mut arena, root);

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    let handled = router.dispatch_key(&mut arena, root, &press(KeyCode::Escape).released());

    assert_eq!(
        *inner_up.borrow(),
        1,
        "the focus owner hears its own release"
    );
    assert_eq!(
        *root_up.borrow(),
        1,
        "and an unclaimed release rises, like a press"
    );
    assert!(!handled, "nobody stopped it");
}

#[test]
fn a_repeating_press_is_never_a_release() {
    // Backspace held down repeats: each repeat is a press, and a view holding a key must not see its
    // own release in the middle of the repeat.
    let (mut arena, root, inner) = nested_boxes();
    let (down, up) = install_both(&mut arena, inner);
    let mut repeating = press(KeyCode::Backspace);
    repeating.repeat = true;

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    router.dispatch_key(&mut arena, root, &repeating);

    assert_eq!((*down.borrow(), *up.borrow()), (1, 0));
}

#[test]
fn a_release_carries_no_repeat_even_when_its_press_did() {
    // A platform repeats presses only; a release inheriting the flag would make a chord layer read
    // the lift as another press of the same key.
    let mut held = press(KeyCode::Char('k'));
    held.repeat = true;
    let released = held.released();
    assert!(!released.repeat);
    assert!(!released.pressed);
    assert_eq!(
        released.code,
        KeyCode::Char('k'),
        "the key is still the same key"
    );
}

#[test]
fn a_release_reaches_a_typed_listener_as_a_release() {
    // The typed channel is one channel for both ends, so the flag has to survive it: an app that
    // tracks held keys reads `pressed`, not two subscriptions that could arrive out of order.
    let (mut arena, root, inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let listeners = TypedListeners::default();
    listeners.on::<KeyEvent>(move |key| {
        log.borrow_mut().push(key.pressed);
        Propagation::Bubble
    });
    arena.get_mut(inner).state.input.typed = listeners;

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(inner));
    router.dispatch_key(&mut arena, root, &press(KeyCode::Char(' ')));
    router.dispatch_key(&mut arena, root, &press(KeyCode::Char(' ')).released());

    assert_eq!(*seen.borrow(), vec![true, false]);
}
