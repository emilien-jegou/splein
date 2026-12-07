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
    let clip = clip.expect("clip axes create a clip region");

    // Both axes are cut, so the region restricts to the projected box.
    assert_eq!(
        clip.restrict(&ResolvedRect::new(-100.0, -100.0, 400.0, 400.0)),
        ResolvedRect::new(0.0, -10.0, 40.0, 90.0)
    );
}

/// A clip that admits no area admits no hit, even when the point sits exactly on its
/// edge: `contains` is inclusive, so an empty clip collapsed onto `(0, 0)` used to
/// answer yes and leave a fully-scrolled-away child clickable on one pixel.
#[test]
fn an_empty_clip_at_the_point_is_a_miss() {
    let bounds = ResolvedRect::new(-50.0, -50.0, 100.0, 100.0);
    let collapsed = ClipAxes::BOTH.bound(&ResolvedRect::new(0.0, 0.0, 0.0, 0.0));

    assert!(bounds.contains(Point::ZERO), "the bounds do cover the origin");
    assert!(
        !contains_clipped(&bounds, Some(collapsed), Point::ZERO),
        "an empty clip cannot contain the point it collapsed onto"
    );
}

/// The same clip one pixel away is still a miss, and a real clip still hits — so the
/// guard is about emptiness, not about refusing clips.
#[test]
fn a_non_empty_clip_still_admits_its_inside() {
    let bounds = ResolvedRect::new(-50.0, -50.0, 100.0, 100.0);
    let clip = ClipAxes::BOTH.bound(&ResolvedRect::new(-10.0, -10.0, 20.0, 20.0));

    assert!(contains_clipped(&bounds, Some(clip), Point::ZERO));
    assert!(!contains_clipped(&bounds, Some(clip), Point::new(40.0, 0.0)));
}
