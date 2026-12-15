// Responsibility: The instrument A20 does not have — whether a layout pass is a function of the
// tree it is handed, or a walk that leaves the tree describing half a frame.

//! A20's gate is "layout is a function from an input snapshot to an output snapshot", and until now
//! there was nothing in the tree that could fail it. This is the part of that gate a single pass can
//! witness: the same intents must produce the same boxes, whoever ran the pass before.
//!
//! What these probes can and cannot say is the point of writing them down. They *can* say that the
//! pass is idempotent — a second pass over an unchanged tree lands every box where the first one did
//! — and that it is independent of history: a tree that has already been laid out at another width
//! lands where a tree built fresh at this one lands. A pass that read or wrote scratch state in place
//! would fail the first, and a pass that accumulated (rather than computed) would fail the second.
//!
//! They *cannot* say the pass is pure: every node's box is written in place, so the input and output
//! snapshots are the same memory, and the "tree untouched in between" half of A20's gate needs the
//! snapshot to be a value rather than a tree. That is the change the item is for, and this file is
//! the tripwire that will notice when it happens — `a_second_pass_is_asked_to_prove_nothing` records
//! the shape the deck currently has.

use super::engine::layout_node_full;
use super::imports::*;
use super::report::LayoutResult;

/// A column of `count` fixed-size boxes inside a fixed-size root, with a gap between them.
fn column(count: usize, width: f32) -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let mut children = Vec::new();
    for _ in 0..count {
        let child = arena.insert(LayoutNode::new(NodeKind::Group));
        arena.get_mut(child).style.width = Size::fill();
        arena.get_mut(child).style.height = Size::Fixed(20.0);
        children.push(child);
    }
    arena.set_children(root, children);
    arena.get_mut(root).style.width = Size::Fixed(width);
    arena.get_mut(root).style.height = Size::Fixed(200.0);
    (arena, root)
}

/// Every node's landed box, in tree order: the output snapshot, as much of one as a tree can carry.
fn boxes(arena: &TreeArena, root: NodeId) -> Vec<ResolvedRect> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        out.push(arena.get(node).resolved_rect);
        let mut children = arena.children(node);
        children.reverse();
        stack.extend(children);
    }
    out
}

/// Runs one full pass and hands back the boxes it landed.
fn pass(arena: &mut TreeArena, root: NodeId, width: f32) -> Vec<ResolvedRect> {
    let mut result = LayoutResult::default();
    layout_node_full(
        arena,
        root,
        Constraints::tight(width, 200.0),
        &mut result,
        Point::ZERO,
    );
    boxes(arena, root)
}

/// The pass is idempotent: a second one over an unchanged tree moves nothing.
///
/// This is the cheapest thing that fails when a pass reads state it wrote — a cache keyed on the
/// previous frame, a scratch flag left set, an early-out that skips a subtree on the second run.
#[test]
fn a_second_pass_over_an_unchanged_tree_lands_the_same_boxes() {
    let (mut arena, root) = column(3, 120.0);
    let first = pass(&mut arena, root, 120.0);
    let second = pass(&mut arena, root, 120.0);
    assert_eq!(first, second, "the same intents landed different boxes");
}

/// The pass is independent of history: a tree laid out at one width and then asked for another lands
/// where a tree built fresh at that width lands.
///
/// This is the property a removed (rather than recomputed) box would break, and the one a cache that
/// outlives the pass would break: the answer has to be a function of the intents, not of the path the
/// tree took to get here.
#[test]
fn a_tree_that_has_laid_out_elsewhere_lands_where_a_fresh_one_lands() {
    let (mut used, used_root) = column(3, 300.0);
    let _ = pass(&mut used, used_root, 300.0);
    let travelled = pass(&mut used, used_root, 120.0);

    let (mut fresh, fresh_root) = column(3, 120.0);
    let fresh_boxes = pass(&mut fresh, fresh_root, 120.0);

    assert_eq!(
        travelled, fresh_boxes,
        "a tree that had been laid out wider kept a trace of it"
    );
}

/// What the deck cannot do yet, recorded where the instrument is.
///
/// The input snapshot and the output snapshot are the same memory: `layout_node_full` takes
/// `&mut TreeArena` and writes each node's box as it walks. So "run it twice from one snapshot" is
/// asking the same tree twice, which the two probes above do, and "with the retained tree untouched
/// in between" has no meaning — there is no second tree to compare against. A20 remains open on that
/// shape: a pass over a snapshot value, so a partial pass can be abandoned and rerun from the same
/// input.
#[test]
fn the_snapshot_is_the_tree_it_writes() {
    let (mut arena, root) = column(2, 100.0);
    let before = boxes(&arena, root);
    assert!(
        before.iter().all(|rect| *rect
            == ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(0.0)
                .height(0.0)
                .build()),
        "a tree starts with no boxes, so the first pass is the only writer: {before:?}"
    );
    let _ = pass(&mut arena, root, 100.0);
    assert_ne!(
        boxes(&arena, root),
        before,
        "the pass wrote the tree it was handed: there is no snapshot to run twice"
    );
}
