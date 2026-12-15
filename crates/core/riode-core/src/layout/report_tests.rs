// Responsibility: Proves the layout report attributes a pass to the boundary subtrees that ran in it.

use super::super::engine::layout_node_full;
use super::super::imports::*;
use super::LayoutResult;

/// A fixed-size group holding one fixed-size group: two boundaries, one inside the other.
fn two_nested_boundaries() -> (TreeArena, NodeId, NodeId) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let child = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(root, vec![child]);
    arena.get_mut(root).style.width = Size::Fixed(200.0);
    arena.get_mut(root).style.height = Size::Fixed(200.0);
    arena.get_mut(child).style.width = Size::Fixed(40.0);
    arena.get_mut(child).style.height = Size::Fixed(40.0);
    (arena, root, child)
}

/// The attribution a frame's total cannot give: each boundary that ran reports its own subtree,
/// and the nested one reports the smaller clock.
#[test]
fn every_boundary_reports_its_own_subtree() {
    let (mut arena, root, child) = two_nested_boundaries();
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(200.0, 200.0),
        &mut result,
        Point::ZERO,
    );
    assert_eq!(
        result.subtrees.len(),
        2,
        "both fixed-size boxes are boundaries and both timed themselves"
    );
    // Post-order: a subtree's clock stops when its dispatcher returns, which is before its
    // parent's does, so the innermost boundary is recorded first. The list is attribution, not
    // draw order.
    let inner = result.subtrees[0];
    let outer = result.subtrees[1];
    assert_eq!(inner.rect.width, 40.0);
    assert_eq!(
        outer.rect,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(200.0)
            .height(200.0)
            .build(),
        "the report carries the landed box, not the requested one"
    );
    assert!(
        outer.elapsed >= inner.elapsed,
        "a parent's clock covers the child's: {} vs {}",
        outer.elapsed.as_nanos(),
        inner.elapsed.as_nanos()
    );
}

/// A node that is not a boundary takes no clock at all — the timer is where the report has
/// somewhere to put it, so a flow of auto-sized children stays untimed.
#[test]
fn a_node_that_is_not_a_boundary_is_not_timed() {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let child = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(root, vec![child]);
    arena.get_mut(root).style.width = Size::Fixed(100.0);
    arena.get_mut(root).style.height = Size::Fixed(100.0);
    // `fit` in both axes: not a boundary, so nothing to attribute.
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(100.0, 100.0),
        &mut result,
        Point::ZERO,
    );
    assert_eq!(
        result.subtrees.len(),
        1,
        "only the root boundary timed itself"
    );
    assert_eq!(result.subtrees[0].rect.width, 100.0);
}

/// A row of recomputed siblings is kept whole, and the count of what layout evaluated stays a count
/// of nodes.
///
/// The two numbers a reader wants are different ones and only one of them was reported: the retained
/// rectangles are the outermost regions the report draws, and the per-node count is the work. A page
/// of flat siblings used to make the record pay a scan of every retained rect per node, so the report
/// cost grew with the square of the page inside the pass it was reporting on.
#[test]
fn a_row_of_siblings_keeps_every_region_and_counts_every_node() {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let rows: Vec<NodeId> = (0..16)
        .map(|_| arena.insert(LayoutNode::new(NodeKind::Group)))
        .collect();
    arena.set_children(root, rows.clone());
    arena.get_mut(root).style.width = Size::Fixed(120.0);
    arena.get_mut(root).style.height = Size::Fixed(64.0);
    for row in rows {
        arena.get_mut(row).style.width = Size::Fixed(120.0);
        arena.get_mut(row).style.height = Size::Fixed(4.0);
    }
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(120.0, 64.0),
        &mut result,
        Point::ZERO,
    );
    assert_eq!(
        result.recomputed_nodes.len(),
        16,
        "no row contains another, so every one of them is an outermost region"
    );
    assert_eq!(
        result.total_nodes, 16,
        "one count per node evaluated below the root, which the report skips on purpose"
    );
}

/// A parent that recomputed absorbs the descendants it recorded, whichever order they ran in.
#[test]
fn a_parent_absorbs_the_descendants_it_recorded() {
    let (mut arena, root, child) = two_nested_boundaries();
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(200.0, 200.0),
        &mut result,
        Point::ZERO,
    );
    // The root is skipped by the report on purpose, so the child is the only region left even though
    // both nodes recomputed.
    assert_eq!(result.recomputed_nodes.len(), 1);
    assert_eq!(result.recomputed_nodes[0].width, 40.0);
    assert_eq!(
        result.total_nodes, 1,
        "the child is the one node evaluated below the root"
    );
    assert_ne!(child, root);
}
