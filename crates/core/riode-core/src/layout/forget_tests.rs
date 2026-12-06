// Responsibility: Proves `layout::forget` — a box whose next move is an arrival, not a glide.

use super::{drain, forget};
use std::cell::RefCell;
use std::rc::Rc;

use super::super::super::dsl::ElementRef;
use super::super::super::reactive::ReactiveRuntime;
use super::super::super::foundation::ResolvedRect;
use super::super::super::tree::{LayoutNode, NodeId, NodeKind, TreeArena};

/// A box, mid-glide, bound to a handle.
fn a_gliding_box() -> (TreeArena, ElementRef) {
    let mut arena = TreeArena::new();
    let id = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.get_mut(id).resolved_rect = ResolvedRect::new(40.0, 0.0, 20.0, 20.0);
    arena.seed_motion(id, -20.0, 0.0);
    let handle = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));
    handle.bind(id);
    (arena, handle)
}

fn node_of(arena: &TreeArena, handle: &ElementRef) -> NodeId {
    handle.node_id().expect("the handle is bound")
}

/// A forget lands the box: what was in flight is dropped, so the box is drawn on the slot layout
/// gave it. This is the gesture case — the intermediate sizes the pointer passed through are not
/// positions the box ever held on screen.
#[test]
fn a_forget_lands_the_motion_in_flight() {
    let (mut arena, handle) = a_gliding_box();
    let id = node_of(&arena, &handle);
    assert!(arena.get(id).layout_offset.is_some(), "the box starts mid-glide");

    forget(&handle);
    drain(&mut arena);

    assert!(arena.get(id).layout_offset.is_none());
    assert_eq!(arena.get(id).painted_rect(), arena.get(id).resolved_rect);
}

/// And the *next* move of that box is an arrival too: the flag the drain sets is consumed by the
/// placement that would otherwise have measured a delta.
#[test]
fn the_next_move_after_a_forget_arrives() {
    let (mut arena, handle) = a_gliding_box();
    let id = node_of(&arena, &handle);
    forget(&handle);
    drain(&mut arena);

    arena.seed_motion(id, -12.0, 0.0);

    assert!(
        arena.get(id).layout_offset.is_none(),
        "a box read as new has no before to glide from"
    );
    assert!(!arena.get(id).forget_layout, "the flag is consumed by the move it applied to");
}

/// One forget covers one move: the move after that is measured normally.
#[test]
fn the_box_glides_again_after_its_arrival() {
    let (mut arena, handle) = a_gliding_box();
    let id = node_of(&arena, &handle);
    forget(&handle);
    drain(&mut arena);
    arena.seed_motion(id, -12.0, 0.0);

    arena.seed_motion(id, -12.0, 0.0);

    assert!(
        arena.get(id).layout_offset.is_some(),
        "the second move is an arrangement change again"
    );
}

/// A request whose handle was never bound is dropped: like a focus request, this is a fact about
/// what is on screen, not a promise to remember.
#[test]
fn an_unbound_handle_is_dropped() {
    let mut arena = TreeArena::new();
    let id = arena.insert(LayoutNode::new(NodeKind::Group));
    let unbound = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));

    forget(&unbound);
    drain(&mut arena);

    assert!(!arena.get(id).forget_layout);
}
