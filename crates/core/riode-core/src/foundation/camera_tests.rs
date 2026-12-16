// Responsibility: Pins the camera's projection — identity, cursor anchoring, composed zooms, precision.

//! What these pin, and why each is a claim the canvas spec makes rather than an implementation
//! detail:
//!
//! - the origin is the viewport's **corner**, so `IDENTITY` is really the identity (§4.1);
//! - a zoom keeps the pixel under the cursor, which is the whole UX of a wheel event;
//! - consecutive zooms **compose**, which is the trap `PlaneView` would have introduced (§4.2);
//! - the `f64` origin keeps `f32` output at pixel precision at world 10⁸ (§4.3).

use super::camera::Camera;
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

    assert!((here.x - 0.0).abs() < 1e-3, "the origin did not project to 0: {here:?}");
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
        assert!(camera.zoom > 0.0 && camera.zoom.is_finite(), "zoom was {}", camera.zoom);
        assert!(camera.to_viewport(WorldPoint::new(1.0, 1.0)).x.is_finite());
    }
}
