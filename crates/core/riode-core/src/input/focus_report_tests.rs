// Responsibility: Proof that focus moving is announced — blur on the node that gave it up, focus
// on the node that took it, in that order, once, with the axis bit already written.

use super::event::FocusInfo;
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::imports::*;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    node
}

/// A root box with two inner boxes, side by side, so focus has somewhere to move.
fn two_boxes() -> (TreeArena, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    let left = arena.insert(box_at(0.0, 0.0, 100.0, 100.0));
    let right = arena.insert(box_at(100.0, 0.0, 100.0, 100.0));
    arena.set_children(root, vec![left, right]);
    (arena, root, left, right)
}

/// Installs `focus` and `blur` handlers on `id`, each logging `(label, focused)`.
fn install_focus_log(
    arena: &mut TreeArena,
    id: NodeId,
    label: &'static str,
    log: Rc<RefCell<Vec<(&'static str, bool)>>>,
) {
    let took = Rc::clone(&log);
    let gave = Rc::clone(&log);
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        focus: Handler::new(move |info: &FocusInfo| {
            took.borrow_mut().push((label, info.focused));
            Propagation::Bubble
        }),
        blur: Handler::new(move |info: &FocusInfo| {
            gave.borrow_mut().push((label, info.focused));
            Propagation::Bubble
        }),
        ..Default::default()
    });
}

#[test]
fn focus_moving_announces_blur_then_focus() {
    // The order is the point: a handler that commits the field it is leaving runs before the next
    // field opens, which is what a form does.
    let (mut arena, _, left, right) = two_boxes();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_focus_log(&mut arena, left, "left", Rc::clone(&log));
    install_focus_log(&mut arena, right, "right", Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(left));
    router.set_focus(&mut arena, Some(right));

    assert_eq!(
        *log.borrow(),
        vec![("left", true), ("left", false), ("right", true)],
        "focus on the first, then blur of it before focus on the second"
    );
}

#[test]
fn focusing_the_node_that_already_owns_focus_announces_nothing() {
    // A press inside a focused field re-focuses it on every click; firing blur+focus there would
    // close a picker the user just opened.
    let (mut arena, _, left, _) = two_boxes();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_focus_log(&mut arena, left, "left", Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(left));
    router.set_focus(&mut arena, Some(left));

    assert_eq!(*log.borrow(), vec![("left", true)]);
}

#[test]
fn clearing_focus_announces_blur_only() {
    let (mut arena, _, left, _) = two_boxes();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_focus_log(&mut arena, left, "left", Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(left));
    router.set_focus(&mut arena, None);

    assert_eq!(*log.borrow(), vec![("left", true), ("left", false)]);
}

#[test]
fn the_slot_does_not_bubble_but_the_typed_channel_is_focusin() {
    // Focus is a node's own state, so the slot is the node's alone. A container that wants to react
    // subscribes to `FocusInfo`: the typed channel walks the parent chain, so that is the focusin
    // shape without a second vocabulary to learn.
    let (mut arena, root, left, _) = two_boxes();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_focus_log(&mut arena, left, "left", Rc::clone(&log));
    install_focus_log(&mut arena, root, "root", Rc::clone(&log));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&heard);
    let listeners = TypedListeners::default();
    listeners.on::<FocusInfo>(move |info| {
        sink.borrow_mut().push(info.focused);
        Propagation::Bubble
    });
    arena.get_mut(root).state.input.typed = listeners;

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(left));

    assert_eq!(
        *log.borrow(),
        vec![("left", true)],
        "the root declared slots and none of them fired: focus does not bubble"
    );
    assert_eq!(
        *heard.borrow(),
        vec![true],
        "the ancestor's listener heard it"
    );
}

#[test]
fn the_handler_runs_with_the_axis_bit_already_written() {
    // Announced after the writes, not before: a handler that restyles or measures its own box must
    // see the state the change left, or it re-derives the old one.
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let boxed = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(root, vec![boxed]);
    let bits = AxisBits::from_specs(&[FOCUSED]);
    let handle = bits.handle.clone();
    arena.get_mut(boxed).state.input.axes = Some(bits);

    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let probe = handle.clone();
    arena.get_mut(boxed).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        focus: Handler::new(move |_: &FocusInfo| {
            sink.borrow_mut().push(probe.has("focused"));
            Propagation::Bubble
        }),
        ..Default::default()
    });

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(boxed));

    assert_eq!(
        *seen.borrow(),
        vec![true],
        "the axis bit is set when the handler runs, not after it"
    );
}
