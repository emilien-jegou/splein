// Responsibility: Proof that a node carrying a camera really projects its subtree — the claim every
// pass reads through `effective_transform` rather than re-deriving.

//! Three claims, each one a way a plane could silently be a plain box:
//!
//! - an identity camera lands a child exactly where ordinary layout would, so a plane costs nothing
//!   until it zooms;
//! - a non-identity camera lands the plane's local point where [`Camera::to_viewport`] says, which is
//!   the arithmetic `plane_transform` folds against the box centre;
//! - the plane's own `transform` composes *inside* the projection, not over it.

use super::imports::*;
use super::*;

use crate::foundation::{Camera, Transform, WorldPoint};

/// A plane of `width`×`height` placed at `(x, y)`, projecting with `camera`.
fn plane(x: f32, y: f32, width: f32, height: f32, camera: Camera) -> LayoutNode {
    let mut node = LayoutNode {
        resolved_rect: ResolvedRect {
            x,
            y,
            width,
            height,
        },
        camera: Some(camera),
        ..LayoutNode::default()
    };
    node.transform = Transform::IDENTITY;
    node
}

/// Where a plane's local point lands on screen: the node's placement, then its effective transform.
fn screen_of(node: &LayoutNode, local: Point) -> Point {
    let placement = Transform::from_translation(node.resolved_rect.x, node.resolved_rect.y);
    placement
        .multiply(&node.effective_transform())
        .transform_point(local)
}

fn nearby(got: Point, want: Point) -> bool {
    (got.x - want.x).abs() < 0.01 && (got.y - want.y).abs() < 0.01
}

#[test]
fn an_identity_plane_places_a_child_like_a_plain_box() {
    let projected = plane(10.0, 20.0, 800.0, 600.0, Camera::IDENTITY);
    let plain = LayoutNode {
        resolved_rect: projected.resolved_rect,
        ..LayoutNode::default()
    };

    assert_eq!(projected.effective_transform(), plain.effective_transform());
    assert_eq!(
        screen_of(&projected, Point::new(300.0, 200.0)),
        Point::new(310.0, 220.0)
    );
}

#[test]
fn a_plane_lands_its_local_point_where_the_camera_says() {
    let camera = Camera::IDENTITY
        .with_origin(WorldPoint::new(120.0, 80.0))
        .with_zoom(2.5);
    let node = plane(10.0, 20.0, 800.0, 600.0, camera);

    for local in [
        Point::new(0.0, 0.0),
        Point::new(300.0, 200.0),
        Point::new(799.0, 599.0),
    ] {
        let want = camera.to_viewport(WorldPoint::new(f64::from(local.x), f64::from(local.y)));
        let want = Point::new(want.x + 10.0, want.y + 20.0);
        assert!(
            nearby(screen_of(&node, local), want),
            "local {local:?} landed at {:?}, not {want:?}",
            screen_of(&node, local)
        );
    }
}

#[test]
fn a_planes_own_transform_composes_inside_the_projection() {
    let camera = Camera::IDENTITY
        .with_origin(WorldPoint::new(50.0, 50.0))
        .with_zoom(1.5);
    let mut node = plane(0.0, 0.0, 400.0, 400.0, camera);
    node.transform = Transform::from_translation(30.0, -20.0);

    let local = Point::new(100.0, 100.0);
    let shifted = WorldPoint::new(f64::from(local.x) + 30.0, f64::from(local.y) - 20.0);
    let want = camera.to_viewport(shifted);

    assert!(
        nearby(screen_of(&node, local), Point::new(want.x, want.y)),
        "the plane's own transform did not compose inside the projection: {:?} is not {want:?}",
        screen_of(&node, local)
    );
}
