// Responsibility: The raster-scale policy — how much magnification a placement asks the atlas to
// rasterize glyph coverage at.

use super::text::magnification::raster_scale;
use riode::foundation::Transform;

/// A rotation and a translation move quads without magnifying anything: the singular values of a
/// rotation are both 1, so neither may ask for more coverage than the device scale.
#[test]
fn rotation_and_translation_do_not_change_the_raster_scale() {
    assert_eq!(raster_scale(1.0, Transform::IDENTITY), 1.0);
    assert_eq!(raster_scale(2.0, Transform::IDENTITY), 2.0);
    assert_eq!(raster_scale(1.0, Transform::from_translation(7.5, -3.25)), 1.0);
    let rotated = raster_scale(1.0, Transform::from_rotation_degrees(31.0));
    assert!((rotated - 1.0).abs() < 1e-5, "rotation scaled the raster to {rotated}");
}

/// A uniform scale is the case the policy exists for: a run drawn at 2x is rasterized at 2x, so
/// its coverage has the resolution its quads do.
#[test]
fn a_uniform_scale_reaches_the_raster() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(2.0, 2.0)), 2.0);
    assert_eq!(raster_scale(2.0, Transform::from_scale(2.0, 2.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.5, 0.5)), 0.5);
}

/// A non-uniform scale follows the axis it magnifies, not the area it covers (T07).
///
/// This is the case the area measure got wrong: `sqrt|det|` of a 4:1 stretch is 2, so the coverage
/// was rasterized at 2x and stretched fourfold on its long axis — the axis that needs the texels is
/// the one that had half of them. The largest singular value is 4, which is what the coverage has to
/// survive. Shear counts for the same reason: it lengthens one direction, so it magnifies it.
#[test]
fn a_non_uniform_scale_follows_its_magnified_axis() {
    let stretched = raster_scale(1.0, Transform::from_scale(4.0, 1.0));
    assert!((stretched - 4.0).abs() < 1e-5, "a 4:1 stretch rasterized at {stretched}");
    let other_axis = raster_scale(1.0, Transform::from_scale(1.0, 4.0));
    assert!(
        (other_axis - stretched).abs() < 1e-6,
        "the answer must not depend on which axis carries the stretch"
    );
    let sheared = raster_scale(1.0, Transform { c: 0.75, ..Transform::IDENTITY });
    assert!(sheared > 1.0, "a sheared run kept a 1x raster: {sheared}");
}

/// The clamp is a memory bound: a transform may ask for 100x, the atlas answers with 4x.
#[test]
fn the_clamp_bounds_what_one_run_can_ask_for() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(100.0, 100.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.01, 0.01)), 0.25);
    // A collapsed axis is not the same as a collapsed placement: `[[1, 0], [0, 0]]` has singular
    // values 1 and 0, so the untouched axis still asks for 1x. The area measure answered 0 here,
    // which said the coverage needed nothing — the one direction it still covers needs it all.
    let flat = raster_scale(1.0, Transform { d: 0.0, ..Transform::IDENTITY });
    assert_eq!(flat, 1.0);
    // A matrix with no scale at all is the case the clamp floor exists for.
    let nothing = raster_scale(
        1.0,
        Transform {
            a: 0.0,
            d: 0.0,
            ..Transform::IDENTITY
        },
    );
    assert_eq!(nothing, 0.25);
}
