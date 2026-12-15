// Responsibility: Proves the engine's own region door snaps what it paints — the rect a box, its
// side rules and its layer all read — instead of trusting `scene::snap`'s unit tests to say so.

//! `scene::snap::align_device_rect` is tested where it lives, in core, against hand-built rects. That
//! proves the rounding rule and proves nothing about the frame: the claim a *sink* makes is that the
//! boxes it stamps arrive on that grid, and the only way to check it is to push a box through the
//! function the sink itself calls.
//!
//! So these probes call [`transform_region`] — the private door `material()`, `begin_layer()` and
//! `end_layer()` all route every rect through. They are the engine's arithmetic, not a second copy of
//! it: if the sink stopped aligning, these fail.

use super::sink::transform_region;
use riode_core::foundation::{Measure, ResolvedRect, Transform};

/// The transform a box is painted under: the device scale, and nothing else.
fn device(scale: f32) -> Transform {
    Transform::from_scale(scale, scale)
}

/// A rule written `1px` is one device pixel tall at every scale, and it starts on a whole pixel.
///
/// This is the claim the whole unit model rests on and the one a reader can check on a 2× display: a
/// hairline that is one *point* thick doubles, a hairline that is one *pixel* thick does not. The
/// height it requests is resolved by `Measure` in points and then scaled by the same transform the
/// engine paints under, so both halves of the rule are exercised here — the unit's resolution and the
/// sink's alignment.
#[test]
fn a_one_pixel_rule_is_one_device_pixel_at_every_scale() {
    let one = Measure::parse("1px", riode_core::foundation::Bare::Pixels).expect("a device pixel");

    for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
        let points = one.points(scale);
        // A rule under a row whose top edge is at a fractional point: 8.3pt is what a stack of
        // `fill` children produces, so the interesting case is the fractional one.
        let region = transform_region(
            device(scale),
            &ResolvedRect::builder()
                .x(0.0)
                .y(8.3)
                .width(40.0)
                .height(points)
                .build(),
        );

        assert_eq!(
            region.height, 1.0,
            "at dsf {scale} a 1px rule is {} device pixels tall",
            region.height
        );
        assert_eq!(region.y.fract(), 0.0, "at dsf {scale} it starts on a pixel");
        assert_eq!(
            region.bottom().fract(),
            0.0,
            "at dsf {scale} it ends on a pixel"
        );
    }
}

/// Two boxes that share a logical edge share a *device* edge, so nothing shows through the join.
///
/// The two sides round the same number, which is why the rule is per-edge rather than per-width: a
/// snapped width would put the second box's start one pixel away from the first box's end, and the
/// seam between a list row and its separator would be a visible light line at every non-integer dsf.
#[test]
fn two_boxes_that_share_a_logical_edge_share_a_device_edge() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let seam = 10.26_f32;
        let left = transform_region(
            device(scale),
            &ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(seam)
                .height(20.0)
                .build(),
        );
        let right = transform_region(
            device(scale),
            &ResolvedRect::builder()
                .x(seam)
                .y(0.0)
                .width(20.0)
                .height(20.0)
                .build(),
        );

        assert_eq!(left.right(), right.x, "at dsf {scale} the seam split");
        assert_eq!(
            right.x.fract(),
            0.0,
            "at dsf {scale} the seam is not on a pixel"
        );
    }
}

/// A sub-pixel box stays a sub-pixel box: it collapses to nothing rather than to one pixel.
///
/// Rounding both edges in their own right is what does this, and it is the case that catches the
/// tempting shortcut — snapping a width up to a minimum would widen a 0.3pt divider into a full
/// pixel column the author never asked for.
#[test]
fn a_box_thinner_than_a_pixel_is_not_widened() {
    let region = transform_region(
        device(1.5),
        &ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(40.0)
            .height(0.2)
            .build(),
    );

    assert_eq!(region.height, 0.0, "a sub-pixel box grew: {region:?}");
    assert_eq!(
        region.width, 60.0,
        "the other axis is untouched: {region:?}"
    );
}

/// A box under a scaling transform still lands on the device grid — the box is snapped, the space it
/// was authored in is not.
///
/// Rounding the *rect* rather than rounding each vertex keeps the snap from tearing the box apart
/// under a scale, because a rotated box's bounding box is what the paint covers either way.
#[test]
fn a_scaled_box_lands_on_the_grid_too() {
    let scale = 1.5_f32;
    let region = transform_region(
        device(scale),
        &ResolvedRect::builder()
            .x(3.3)
            .y(4.7)
            .width(10.0)
            .height(6.0)
            .build(),
    );

    assert_eq!(region.x.fract(), 0.0, "{region:?}");
    assert_eq!(region.y.fract(), 0.0, "{region:?}");
    assert_eq!(region.right().fract(), 0.0, "{region:?}");
    assert_eq!(region.bottom().fract(), 0.0, "{region:?}");
    // 3.3pt → 4.95px, 13.3pt → 19.95px: the two edges round to 5 and 20.
    assert_eq!((region.x, region.width), (5.0, 15.0), "{region:?}");
}
