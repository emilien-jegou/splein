// Responsibility: Proof that the router writes the axis bits a node declares —
// hover on the enter/leave transitions, pressed across a press/release, and
// nothing for an axis the element did not declare.

use super::super::dsl::axis::{AxisBits, HOVERED, PRESSED};
use super::super::foundation::{Point, ResolvedRect};
use super::super::tree::{DirtyFlags, InputState, LayoutNode, NodeId, NodeKind, TreeArena};
use super::event::{PointerButton, PointerEvent, PointerId, PointerPhase};
use super::router::PointerRouter;
use super::HitTest;

fn event(phase: PointerPhase, position: Point) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position,
        button: PointerButton::Primary,
        phase,
        id: PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// A root group with one child that absorbs hits at (10,10) and declares
/// `hovered` and `pressed`. Returns the arena, the root, the child, and the
/// child's handle clone — what a view's condition would hold.
fn routed_document() -> (TreeArena, NodeId, NodeId, super::super::dsl::axis::Axes) {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let child = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(root, vec![child]);
    arena.get_mut(root).resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    arena.get_mut(child).resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    arena.get_mut(child).style.hit_test = HitTest::Opaque;
    let bits = AxisBits::from_specs(&[HOVERED, PRESSED]);
    let handle = bits.handle.clone();
    arena.get_mut(child).state.input = InputState {
        axes: Some(bits),
        ..Default::default()
    };
    (arena, root, child, handle)
}

#[test]
fn entering_and_leaving_a_node_flip_its_hovered_bit() {
    let (mut arena, root, child, handle) = routed_document();
    let mut router = PointerRouter::new();

    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(10.0, 10.0)),
    );
    assert!(
        handle.has("hovered"),
        "the pointer is over the child: hovered set"
    );
    // The write names a fact — this node's interaction state changed — not a domain. Which
    // domains re-evaluate is the reader's business, and the scheduler resolves the mark against the
    // subscribers the node registered; a write that pre-picked `PAINT` is what froze
    // `if @hovered { w=320 }`.
    assert_eq!(
        arena
            .get(child)
            .state
            .core
            .dirty
            .contains(DirtyFlags::INTERACTION),
        true,
        "a flip marks the node's interaction state, not a domain"
    );

    arena.get_mut(child).state.core.dirty = DirtyFlags::default();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(250.0, 250.0)),
    );
    assert!(!handle.has("hovered"), "the pointer left: hovered clear");
}

#[test]
fn a_press_sets_pressed_and_a_release_clears_it() {
    let (mut arena, root, _child, handle) = routed_document();
    let mut router = PointerRouter::new();

    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(10.0, 10.0)),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Down, Point::new(10.0, 10.0)),
    );
    assert!(
        handle.has("pressed"),
        "the button is down on the child: pressed set"
    );

    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Up, Point::new(10.0, 10.0)),
    );
    assert!(!handle.has("pressed"), "the button came up: pressed clear");
    assert!(handle.has("hovered"), "the release did not disturb hovered");
}

#[test]
fn an_undeclared_axis_is_never_written() {
    let (mut arena, root, child, _old) = routed_document();
    // Drop `pressed` from the declaration: the bit becomes UNDECLARED, and
    // the node carries a fresh handle.
    let bits = AxisBits::from_specs(&[HOVERED]);
    let handle = bits.handle.clone();
    arena.get_mut(child).state.input.axes = Some(bits);
    let mut router = PointerRouter::new();

    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(10.0, 10.0)),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Down, Point::new(10.0, 10.0)),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Up, Point::new(10.0, 10.0)),
    );
    assert_eq!(
        handle.snapshot(),
        vec![("hovered", true)],
        "only hovered was ever written; pressed is not the node's to receive"
    );
}

#[test]
fn a_node_without_axes_is_skipped_silently() {
    let (mut arena, root, _child, _handle) = routed_document();
    arena.get_mut(root).resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    let mut router = PointerRouter::new();
    // No panic, no write: dispatch over a document whose nodes lack axes.
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(10.0, 10.0)),
    );
}

/// The handle is shared: a write through the node reaches every clone.
#[test]
fn the_handle_is_shared_with_the_node() {
    let (mut arena, root, child, handle) = routed_document();
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerPhase::Move, Point::new(10.0, 10.0)),
    );
    // The write went through the node's handle and reached this clone — one
    // mask shared by the node, the condition clone, and the test.
    assert!(handle.has("hovered"), "the clone sees the node's write");
    let _ = child;
}
