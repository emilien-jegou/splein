// Responsibility: The raster-scale policy — which placement scales reach glyph raster identity.

use super::text::raster_scale;
use riode::foundation::Transform;

/// A rotation and a shear move and stretch quads without asking for more coverage: their
/// area-preserving magnitude is 1, so they must leave the raster scale at the device scale.
#[test]
fn rotation_and_shear_do_not_change_the_raster_scale() {
    assert_eq!(raster_scale(1.0, Transform::IDENTITY), 1.0);
    assert_eq!(raster_scale(2.0, Transform::IDENTITY), 2.0);
    assert_eq!(raster_scale(1.0, Transform::from_translation(7.5, -3.25)), 1.0);
    let rotated = raster_scale(1.0, Transform::from_rotation_degrees(31.0));
    assert!((rotated - 1.0).abs() < 1e-5, "rotation scaled the raster to {rotated}");
    let sheared = raster_scale(1.0, Transform { c: 0.75, ..Transform::IDENTITY });
    assert!((sheared - 1.0).abs() < 1e-5, "shear scaled the raster to {sheared}");
}

/// A uniform scale is the case the policy exists for: a run drawn at 2x is rasterized at 2x, so
/// its coverage has the resolution its quads do.
#[test]
fn a_uniform_scale_reaches_the_raster() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(2.0, 2.0)), 2.0);
    assert_eq!(raster_scale(2.0, Transform::from_scale(2.0, 2.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.5, 0.5)), 0.5);
}

/// A non-uniform scale gets the geometric mean, which is the only answer one bitmap can give for
/// two axes: `sqrt 2` for a 2x/1x, spending half the extra coverage the wrong axis would need.
#[test]
fn a_non_uniform_scale_gets_the_geometric_mean() {
    let diagonal = raster_scale(1.0, Transform::from_scale(2.0, 1.0));
    assert!((diagonal - std::f32::consts::SQRT_2).abs() < 1e-5, "{diagonal}");
    assert!(
        (raster_scale(1.0, Transform::from_scale(2.0, 1.0))
            - raster_scale(1.0, Transform::from_scale(1.0, 2.0)))
        .abs()
            < 1e-6,
        "the mean must not depend on which axis carries the scale"
    );
}

/// The clamp is a memory bound: a transform may ask for 100x, the atlas answers with 4x.
#[test]
fn the_clamp_bounds_what_one_run_can_ask_for() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(100.0, 100.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.01, 0.01)), 0.25);
    // A degenerate matrix has no scale to give; it must not produce a zero or NaN raster.
    let flat = raster_scale(1.0, Transform { d: 0.0, ..Transform::IDENTITY });
    assert_eq!(flat, 0.25);
}
