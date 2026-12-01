// Responsibility: Regression tests for hit-test bounds and clipping edge cases.

use super::{contains_clipped, node_bounds};
use super::super::imports::{ClipAxes, Point, ResolvedRect, Transform};
use super::super::imports::{LayoutNode, TreeArena};

#[test]
fn empty_visual_bounds_never_hit_the_window_origin() {
    assert!(!contains_clipped(
        &ResolvedRect::default(),
        None,
        Point::ZERO,
    ));
}

#[test]
fn clip_bounds_project_the_node_scale() {
    let mut arena = TreeArena::new();
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::new(10.0, 20.0, 20.0, 30.0);
    node.transform = Transform::from_scale(2.0, 3.0);
    node.style.clip = ClipAxes::BOTH;
    let id = arena.insert(node);

    let (_, _, clip) = node_bounds(&arena, id, Transform::IDENTITY, None);
    let clip = clip.expect("clip axes create a clip rectangle");

    assert_eq!(clip, ResolvedRect::new(0.0, -10.0, 40.0, 90.0));
}
