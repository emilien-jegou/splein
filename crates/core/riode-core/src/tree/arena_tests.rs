// Responsibility: Regression tests for arena geometry-cache validity and sound access.

use super::TreeArena;
use super::super::imports::ResolvedRect;
use super::super::node::LayoutNode;

#[test]
fn shared_absolute_transform_queries_cache_and_refresh_by_frame() {
    let mut arena = TreeArena::new();
    let parent = arena.insert(LayoutNode::default());
    let child = arena.insert(LayoutNode::default());
    arena.set_children(parent, vec![child]);
    arena.get_mut(parent).resolved_rect = ResolvedRect::new(10.0, 0.0, 20.0, 20.0);
    arena.get_mut(child).resolved_rect = ResolvedRect::new(3.0, 0.0, 5.0, 5.0);

    assert_eq!(arena.node_absolute_transform(child).tx, 13.0);
    assert_eq!(arena.node_absolute_transform(child).tx, 13.0);

    arena.get_mut(parent).resolved_rect.x = 20.0;
    arena.bump_tx_frame();
    assert_eq!(arena.node_absolute_transform(child).tx, 23.0);
}

#[test]
fn watched_geometry_uses_current_ancestor_translation_without_relayout() {
    let mut arena = TreeArena::new();
    let parent = arena.insert(LayoutNode::default());
    let child = arena.insert(LayoutNode::default());
    arena.set_children(parent, vec![child]);
    arena.get_mut(parent).resolved_rect = ResolvedRect::new(10.0, 0.0, 20.0, 20.0);
    arena.get_mut(child).resolved_rect = ResolvedRect::new(3.0, 0.0, 5.0, 5.0);
    let mut published = None;
    arena.publish_watched([parent], |_, geometry| published = Some(geometry));
    let initial = published.take().expect("parent geometry was published");
    assert_eq!(initial.rect.x, 10.0);
    assert_eq!(initial.children[0].x, 13.0);

    arena.get_mut(parent).resolved_rect.x = 20.0;
    arena.bump_tx_frame();
    arena.publish_watched([parent], |_, geometry| published = Some(geometry));
    let moved = published.expect("parent geometry was republished");
    assert_eq!(moved.rect.x, 20.0);
    assert_eq!(moved.children[0].x, 23.0);
}
