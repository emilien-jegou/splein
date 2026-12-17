// Responsibility: Regression tests for hit-test bounds and clipping edge cases.

use super::super::imports::{ClipAxes, Point, ResolvedRect, Transform};
use super::super::imports::{LayoutNode, NodeKind, TreeArena};
use super::{contains_clipped, node_bounds};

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
    node.resolved_rect = ResolvedRect::builder()
        .x(10.0)
        .y(20.0)
        .width(20.0)
        .height(30.0)
        .build();
    node.transform = Transform::from_scale(2.0, 3.0);
    node.style.clip = ClipAxes::BOTH;
    let id = arena.insert(node);

    let clip = node_bounds(&arena, id, Transform::IDENTITY, None).clip;
    let clip = clip.expect("clip axes create a clip region");

    // Both axes are cut, so the region restricts to the projected box.
    assert_eq!(
        clip.restrict(
            &ResolvedRect::builder()
                .x(-100.0)
                .y(-100.0)
                .width(400.0)
                .height(400.0)
                .build()
        ),
        ResolvedRect::builder()
            .x(0.0)
            .y(-10.0)
            .width(40.0)
            .height(90.0)
            .build()
    );
}

/// A clip that admits no area admits no hit, even when the point sits exactly on its
/// edge: `contains` is inclusive, so an empty clip collapsed onto `(0, 0)` used to
/// answer yes and leave a fully-scrolled-away child clickable on one pixel.
#[test]
fn an_empty_clip_at_the_point_is_a_miss() {
    let bounds = ResolvedRect::builder()
        .x(-50.0)
        .y(-50.0)
        .width(100.0)
        .height(100.0)
        .build();
    let collapsed = ClipAxes::BOTH.bound(
        &ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(0.0)
            .height(0.0)
            .build(),
    );

    assert!(
        bounds.contains(Point::ZERO),
        "the bounds do cover the origin"
    );
    assert!(
        !contains_clipped(&bounds, Some(collapsed), Point::ZERO),
        "an empty clip cannot contain the point it collapsed onto"
    );
}

/// The same clip one pixel away is still a miss, and a real clip still hits — so the
/// guard is about emptiness, not about refusing clips.
#[test]
fn a_non_empty_clip_still_admits_its_inside() {
    let bounds = ResolvedRect::builder()
        .x(-50.0)
        .y(-50.0)
        .width(100.0)
        .height(100.0)
        .build();
    let clip = ClipAxes::BOTH.bound(
        &ResolvedRect::builder()
            .x(-10.0)
            .y(-10.0)
            .width(20.0)
            .height(20.0)
            .build(),
    );

    assert!(contains_clipped(&bounds, Some(clip), Point::ZERO));
    assert!(!contains_clipped(
        &bounds,
        Some(clip),
        Point::new(40.0, 0.0)
    ));
}

/// The smallest pass that states corners: it is the shape a `rounded=`/`shape=` prop lowers to, cut
/// down to the one thing hit testing reads.
struct Corners(f32);

impl crate::foundation::Pass for Corners {
    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &crate::foundation::Geo, _lanes: &mut [f32]) {}

    fn resolve_geo(&self, geo: &mut crate::foundation::Geo) {
        geo.corners = [self.0; 4];
    }
}

/// A rounded box is hit only where it paints. The corner of a card is transparent, so the click on
/// it belongs to whatever the corner reveals — and before this, it belonged to the card, which is
/// the one thing a rectangular test cannot get right.
#[test]
fn a_rounded_box_hands_its_cut_corner_to_what_is_underneath() {
    let mut arena = TreeArena::new();
    let backdrop = arena.insert({
        let mut node = LayoutNode::new(NodeKind::Group);
        node.resolved_rect = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(200.0)
            .height(200.0)
            .build();
        node
    });
    let card = arena.insert({
        let mut node = LayoutNode::new(NodeKind::Group);
        node.resolved_rect = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(100.0)
            .height(100.0)
            .build();
        node.style.paint.shape = Some(crate::foundation::ShapeContainer::new(Corners(32.0)));
        node
    });
    arena.set_children(backdrop, vec![card]);

    let corner = super::hit_chain(&arena, backdrop, Point::new(2.0, 2.0));
    assert!(
        corner.iter().all(|hit| hit.id != card),
        "the cut corner is not painted, so the card is not hit there"
    );
    assert_eq!(
        corner.first().map(|hit| hit.id),
        Some(backdrop),
        "the click belongs to what shows through the corner"
    );

    let middle = super::hit_chain(&arena, backdrop, Point::new(50.0, 50.0));
    assert_eq!(
        middle.first().map(|hit| hit.id),
        Some(card),
        "inside the silhouette the card is on top, as painted"
    );
}

/// A plane is clicked where the plane is, not where the world inside it has been panned to.
///
/// The plane's camera is the projection of its *children*: they are placed in world units and the
/// matrix is what turns those into window points. Reading the projection into the plane's own box
/// made the canvas a target only while the world happened to sit under the pointer, and after a few
/// pans the clickable canvas had walked off the window entirely — the demo's "panning stops working
/// for no reason", which was this: the press landed on the board behind a plane that had moved.
#[test]
fn a_plane_is_hit_where_it_sits_and_not_where_its_camera_has_travelled() {
    let mut arena = TreeArena::new();
    let board = arena.insert({
        let mut node = LayoutNode::new(NodeKind::Group);
        node.resolved_rect = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(800.0)
            .height(600.0)
            .build();
        node
    });
    let plane = arena.insert({
        let mut node = LayoutNode::new(NodeKind::Group);
        node.resolved_rect = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(800.0)
            .height(600.0)
            .build();
        // The world has been dragged 600 points right: the projection puts its content well off the
        // window, and the plane's own box has not moved at all.
        node.camera = Some(
            crate::foundation::Camera::IDENTITY.with_origin(crate::foundation::WorldPoint::new(
                -600.0, 0.0,
            )),
        );
        node
    });
    arena.set_children(board, vec![plane]);

    let chain = super::hit_chain(&arena, board, Point::new(120.0, 80.0));
    assert_eq!(
        chain.first().map(|hit| hit.id),
        Some(plane),
        "the plane covers the window, however far its world has moved"
    );
}
