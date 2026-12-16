// Responsibility: Pins the camera's projection — identity, cursor anchoring, composed zooms, precision.

//! What these pin, and why each is a claim the canvas spec makes rather than an implementation
//! detail:
//!
//! - the origin is the viewport's **corner**, so `IDENTITY` is really the identity (§4.1);
//! - a zoom keeps the pixel under the cursor, which is the whole UX of a wheel event;
//! - consecutive zooms **compose**, which is the trap `PlaneView` would have introduced (§4.2);
//! - the `f64` origin keeps `f32` output at pixel precision at world 10⁸ (§4.3).

use super::camera::{Camera, REBASE_QUANTUM};
use super::geometry::{Point, ResolvedRect};
use super::world::WorldPoint;

/// A viewport-shaped rect: the plane's box, in window coordinates.
fn viewport() -> ResolvedRect {
    ResolvedRect {
        x: 10.0,
        y: 20.0,
        width: 800.0,
        height: 600.0,
    }
}

#[test]
fn identity_projects_world_coordinates_unchanged() {
    let camera = Camera::IDENTITY;
    let world = WorldPoint::new(20.0, 30.0);
    assert_eq!(camera.to_viewport(world), Point::new(20.0, 30.0));
    assert_eq!(camera.to_world(Point::new(20.0, 30.0)), world);
    assert_eq!(camera.zoom, 1.0);
    assert_eq!(camera.origin, WorldPoint::ZERO);
}

#[test]
fn a_zoom_keeps_the_point_under_the_cursor() {
    let camera = Camera::IDENTITY
        .with_origin(WorldPoint::new(100.0, 200.0))
        .with_zoom(1.5);
    let at = Point::new(400.0, 300.0);
    let anchored = camera.to_world(at);

    let zoomed = camera.zoom_at(at, 1.1);
    let landed = zoomed.to_viewport(anchored);

    assert!(
        (landed.x - at.x).abs() < 1e-3 && (landed.y - at.y).abs() < 1e-3,
        "the point under the cursor moved: {landed:?} is not {at:?}"
    );
    assert!((zoomed.zoom - 1.65).abs() < 1e-6);
}

#[test]
fn consecutive_zooms_compose() {
    // The failure this catches is a camera op that reads a projection snapshot: three events in one
    // frame would then land 1.1x instead of 1.1^3, because each reads the same resolved state.
    let mut camera = Camera::IDENTITY;
    for _ in 0..3 {
        camera = camera.zoom_at(Point::new(400.0, 300.0), 1.1);
    }
    assert!(
        (camera.zoom - 1.331).abs() < 1e-5,
        "three 1.1x zooms landed on {} rather than 1.331",
        camera.zoom
    );
}

#[test]
fn a_no_op_zoom_does_not_drift_the_origin() {
    // A wheel event that names no change must be exactly the same camera: the regression is a
    // camera that recomputes its origin from a rounded anchor and creeps on every event.
    let camera = Camera::IDENTITY
        .with_origin(WorldPoint::new(1234.5, 9876.5))
        .with_zoom(3.0);
    assert_eq!(camera.zoom_at(Point::new(400.0, 300.0), 1.0), camera);
}

#[test]
fn the_world_origin_keeps_f32_output_at_pixel_precision() {
    // f32 spacing at 1e8 is 8 units, so a coordinate *held* in f32 could not express a 0.05-unit
    // move there. The camera asserts nothing about that: the subtraction happens in f64 and the cast
    // is last, which is why two neighbouring points stay distinct at zoom 8.
    let spacing = f32::from_bits(1e8_f32.to_bits() + 1) - 1e8_f32;
    assert!(spacing >= 8.0, "f32 spacing at 1e8 is {spacing}");

    let camera = Camera::from_zoom(8.0).with_origin(WorldPoint::new(1e8, 0.0));
    let here = camera.to_viewport(WorldPoint::new(1e8, 0.0));
    let next = camera.to_viewport(WorldPoint::new(1e8 + 0.05, 0.0));

    assert!(
        (here.x - 0.0).abs() < 1e-3,
        "the origin did not project to 0: {here:?}"
    );
    assert!(
        (next.x - 0.4).abs() < 1e-3,
        "a 0.05-unit move at world 1e8 collapsed: {next:?}"
    );
}

#[test]
fn the_visible_world_covers_exactly_the_viewport() {
    let camera = Camera::from_zoom(2.0).with_origin(WorldPoint::new(1000.0, 2000.0));
    let seen = camera.visible_world(viewport());

    assert!((seen.x - 1005.0).abs() < 1e-9, "left edge was {}", seen.x);
    assert!((seen.y - 2010.0).abs() < 1e-9, "top edge was {}", seen.y);
    assert!((seen.width - 400.0).abs() < 1e-9);
    assert!((seen.height - 300.0).abs() < 1e-9);

    let corner = camera.to_viewport(WorldPoint::new(seen.right(), seen.bottom()));
    let expected = Point::new(viewport().right(), viewport().bottom());
    assert!(
        (corner.x - expected.x).abs() < 1e-3 && (corner.y - expected.y).abs() < 1e-3,
        "the far corner of the seen rect projected to {corner:?}, not {expected:?}"
    );
}

#[test]
fn a_scale_that_cannot_be_divided_by_is_refused() {
    // A camera is a `Prop`, so it will be built from a signal one day; a zero or a NaN there must
    // not make every conversion infinite.
    for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
        let camera = Camera::from_zoom(bad);
        assert!(
            camera.zoom > 0.0 && camera.zoom.is_finite(),
            "zoom was {}",
            camera.zoom
        );
        assert!(camera.to_viewport(WorldPoint::new(1.0, 1.0)).x.is_finite());
    }
}

/// What the engine does with the matrix a plane carries: the linear part about the box centre.
///
/// Mirrors `LayoutNode::effective_transform`, and it is mirrored *here* on purpose — the value layer
/// states what a plane's matrix must be, and the node layer is what applies it. A drift between the
/// two is a picture that scales about the wrong point.
fn folded(tx: crate::foundation::transform::Transform, size: (f32, f32), p: Point) -> Point {
    let (cx, cy) = (size.0 * 0.5, size.1 * 0.5);
    let tx_eff = tx.tx + cx - (tx.a * cx + tx.c * cy);
    let ty_eff = tx.ty + cy - (tx.b * cx + tx.d * cy);
    Point::new(
        tx.a * p.x + tx.c * p.y + tx_eff,
        tx.b * p.x + tx.d * p.y + ty_eff,
    )
}

/// The local coordinate a plane holds for a world point: the world point, rebased.
///
/// Not the world point itself — a matrix is `f32`, so what a plane's box can hold is the distance
/// from [`Camera::rebase`], and the matrix spends that base in its translate. `folded` applied to
/// this is exactly what a `<node>` at `world` projects to.
fn local(camera: Camera, world: WorldPoint) -> Point {
    let base = camera.rebase();
    Point::new((world.x - base.x) as f32, (world.y - base.y) as f32)
}

#[test]
fn a_plane_transform_reproduces_the_viewport_conversion() {
    // Identity, zoom, and a camera far from the world origin, all at one box size: the matrix the
    // node folds must agree with `to_viewport` for the same points, or a plane's content lands
    // somewhere the camera says it should not.
    let size = (800.0, 600.0);
    let cameras = [
        Camera::IDENTITY,
        Camera::from_zoom(2.5),
        Camera::from_zoom(0.375).with_origin(WorldPoint::new(-1234.5, 9876.25)),
    ];
    for camera in cameras {
        let matrix = camera.plane_transform(size);
        for world in [
            WorldPoint::new(0.0, 0.0),
            WorldPoint::new(120.0, -40.0),
            WorldPoint::new(-9999.0, 0.5),
        ] {
            let want = camera.to_viewport(world);
            let got = folded(matrix, size, local(camera, world));
            assert!(
                (got.x - want.x).abs() < 0.01 && (got.y - want.y).abs() < 0.01,
                "{world:?} at zoom {} landed on {got:?}, not {want:?}",
                camera.zoom
            );
        }
    }
}

#[test]
fn a_plane_transform_is_exact_while_its_local_coordinates_are_small() {
    // A matrix is `f32` and so is the box it projects, so what a plane can hold is the distance from
    // its rebase — which is what `<node>` produces when it spends an `f64` placement. This pins the
    // two terms the base leaves behind: a local coordinate of a few thousand units, and a translate
    // of the same size, cancelling to a sub-pixel answer.
    let size = (800.0, 600.0);
    let camera = Camera::from_zoom(8.0).with_origin(WorldPoint::new(1e4, 0.0));
    let matrix = camera.plane_transform(size);
    let at_origin = folded(matrix, size, local(camera, WorldPoint::new(1e4, 0.0)));
    let next = folded(
        matrix,
        size,
        local(camera, WorldPoint::new(1e4 + 0.05, 0.0)),
    );
    assert!(
        at_origin.x.abs() < 0.01,
        "the point the camera looks at landed on {at_origin:?}, not on 0"
    );
    assert!(
        (next.x - at_origin.x - 0.4).abs() < 0.01,
        "a twentieth of a unit came out as {:.3} px, not 0.4",
        next.x - at_origin.x
    );
}

#[test]
fn the_rebase_is_nearest_and_stays_put_across_the_world_origin() {
    // Floored, an origin just left of zero put the base a whole quantum away while an origin just
    // right of it put the base at zero — a 131 072-unit jump for a one-unit pan, and every local
    // coordinate in the plane with it.
    let left = Camera::IDENTITY.with_origin(WorldPoint::new(-0.5, -0.5));
    let right = Camera::IDENTITY.with_origin(WorldPoint::new(0.5, 0.5));
    assert_eq!(left.rebase(), WorldPoint::ZERO);
    assert_eq!(right.rebase(), WorldPoint::ZERO);

    // And the base never drifts further than half a quantum from the camera looking at it, which is
    // what bounds every rebased coordinate a plane holds.
    for origin in [0.0, 1e4, -1e4, 1e8, -1e8, 6.5e4, -6.5e4] {
        let camera = Camera::IDENTITY.with_origin(WorldPoint::new(origin, origin));
        let base = camera.rebase();
        assert!(
            (origin - base.x).abs() <= REBASE_QUANTUM * 0.5,
            "an origin of {origin} rebased to {} — more than half a quantum away",
            base.x
        );
        assert_eq!(
            base.x % REBASE_QUANTUM,
            0.0,
            "the base is not a quantum multiple"
        );
    }
}
