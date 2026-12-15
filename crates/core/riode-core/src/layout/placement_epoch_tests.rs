// Responsibility: Proof that a layout pass reports every box it moves, and only the ones it moves.

//! The damage walk prunes on `RectEpoch`, and the whole safety argument is that every door that moves
//! a box reports itself. Layout owns three of those doors — a placement, a cached size, a full
//! resolve — and they are the ones that run on every changed frame, so they are the ones a missing
//! report would hide in.
//!
//! Both directions are asserted here, because the prune needs both. A pass that moved a box and did
//! not report it leaves stale pixels, and a pass that reported a box it did *not* move keeps the whole
//! document unprunable for a frame — which, on a tree that relayouts every frame without moving
//! anything, is every frame.
//!
//! What a layout pass cannot be asked here is whether the walk then prunes: nothing has painted yet,
//! so nothing can be committed. That half is `pipeline::damage::damage_prune_tests`.

use super::engine::layout_node_full;
use super::imports::*;
use super::report::LayoutResult;

/// The epoch a node's subtree carries, which is what the damage walk reads.
fn epoch(arena: &TreeArena, id: NodeId) -> u64 {
    arena.get(id).state.core.rect_epoch.aggregate()
}

/// A column of `count` boxes of `height` inside a fixed root, each `fill` across it.
fn column(count: usize, height: f32) -> (TreeArena, NodeId, Vec<NodeId>) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let mut children = Vec::new();
    for _ in 0..count {
        let child = arena.insert(LayoutNode::new(NodeKind::Group));
        arena.get_mut(child).style.width = Size::fill();
        arena.get_mut(child).style.height = Size::Fixed(height);
        children.push(child);
    }
    arena.set_children(root, children.clone());
    arena.get_mut(root).style.width = Size::Fixed(120.0);
    arena.get_mut(root).style.height = Size::Fixed(200.0);
    (arena, root, children)
}

/// Runs one full layout pass over the tree.
fn pass(arena: &mut TreeArena, root: NodeId) {
    layout_node_full(
        arena,
        root,
        Constraints::tight(120.0, 200.0),
        &mut LayoutResult::default(),
        Point::ZERO,
    );
}

/// Every box the first pass lands moved, so every box reports: the root's own box and its children's
/// slots are all different from the zeroes they started at.
#[test]
fn a_first_pass_reports_every_box_it_lands() {
    let (mut arena, root, children) = column(3, 20.0);
    // Building the column attached the children, which is itself a report: the parent's painted
    // union is not the one it had. The children have never been placed, so they carry nothing.
    let built = epoch(&arena, root);
    for &child in &children {
        assert_eq!(epoch(&arena, child), 0, "an unplaced box has moved nowhere");
    }
    pass(&mut arena, root);
    assert!(epoch(&arena, root) > built, "the root's own box moved");
    for child in children {
        assert!(epoch(&arena, child) > 0, "a placed child must report itself");
    }
}

/// The dangerous direction: a pass that lands every box where it already was must report *nothing*,
/// or a page that relayouts every frame can never be pruned however still it is.
#[test]
fn a_second_pass_over_an_unchanged_tree_reports_nothing() {
    let (mut arena, root, _) = column(3, 20.0);
    pass(&mut arena, root);
    let banked = epoch(&arena, root);
    pass(&mut arena, root);
    assert_eq!(
        epoch(&arena, root),
        banked,
        "a pass that moved nothing stamped the tree anyway",
    );
}

/// A move reports the box and the ancestors whose painted union it is part of — and no further. The
/// siblings that did not move stay settled, which is exactly the row the damage walk is meant to
/// skip; this is the frame that says so from the write side.
///
/// The last box of the column is the one that grows, because a sibling *below* it would be pushed
/// down and legitimately report itself. That is the whole shape of the saving: the boxes a change
/// moves report, and the boxes it does not move stay quiet.
#[test]
fn a_move_reports_its_box_and_its_ancestors_only() {
    let (mut arena, root, children) = column(3, 20.0);
    pass(&mut arena, root);
    let before = epoch(&arena, root);
    let settled: Vec<u64> = children[..2].iter().map(|&c| epoch(&arena, c)).collect();
    let grown = children[2];

    arena.get_mut(grown).style.height = Size::Fixed(48.0);
    arena.mark_dirty(grown, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    pass(&mut arena, root);

    assert!(epoch(&arena, grown) > before, "the box that moved reported itself");
    assert!(epoch(&arena, root) > before, "and lifted the fact to its parent");
    for (untouched, &was) in children[..2].iter().zip(&settled) {
        assert_eq!(
            epoch(&arena, *untouched),
            was,
            "a sibling that did not move must stay settled, or the walk can never skip it",
        );
    }
}

/// A box that changes size without moving still reports: the damage walk damages the box it grew into,
/// which is a rect fact even though the origin did not change.
#[test]
fn a_box_that_only_grows_reports_itself() {
    let (mut arena, root, children) = column(3, 20.0);
    pass(&mut arena, root);
    let before = epoch(&arena, children[0]);
    arena.get_mut(children[0]).style.height = Size::Fixed(30.0);
    arena.mark_dirty(children[0], DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    pass(&mut arena, root);
    assert!(
        epoch(&arena, children[0]) > before,
        "a grown box is a new box to the framebuffer",
    );
}
