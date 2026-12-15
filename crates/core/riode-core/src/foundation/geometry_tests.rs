// Responsibility: Tests rectangle snapping at subpixel and non-finite boundaries.

use super::ResolvedRect;

/// A card's box, as a fractional layout hands it over.
fn card(x: f32, y: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(215.8)
        .height(146.4)
        .build()
}

#[test]
fn snapping_is_outward_and_idempotent() {
    let snapped = card(214.7, 12.25).snapped_to_texels();
    assert_eq!(
        snapped,
        ResolvedRect::builder()
            .x(214.0)
            .y(12.0)
            .width(217.0)
            .height(147.0)
            .build()
    );
    assert!(snapped.x <= 214.7 && snapped.y <= 12.25);
    assert!(snapped.right() >= 214.7 + 215.8 && snapped.bottom() >= 12.25 + 146.4);
    assert_eq!(snapped.snapped_to_texels(), snapped);
}

/// The origin holds within one texel while the outward extent can grow at an edge crossing.
#[test]
fn a_quarter_pixel_sweep_holds_the_origin_and_grows_the_extent_by_at_most_one() {
    let start = card(214.0, 30.0).snapped_to_texels();
    for step in 1..4 {
        let swept = card(214.0 + 0.25 * step as f32, 30.0).snapped_to_texels();
        let region = card(214.0 + 0.25 * step as f32, 30.0);
        assert_eq!(swept.x, start.x);
        assert_eq!(swept.y, start.y);
        assert!(swept.right() >= region.right() && swept.bottom() >= region.bottom());
        assert!(
            (swept.width - start.width).abs() <= 1.0 && (swept.height - start.height).abs() <= 1.0
        );
    }
    let crossed = card(215.1, 30.0).snapped_to_texels();
    assert_eq!(crossed.x, start.x + 1.0);
    assert_eq!(crossed.height, start.height);
}

#[test]
fn a_subpixel_box_still_occupies_a_texel() {
    let sliver = ResolvedRect::builder()
        .x(10.4)
        .y(20.4)
        .width(0.4)
        .height(0.4)
        .build()
        .snapped_to_texels();
    assert_eq!(
        sliver,
        ResolvedRect::builder()
            .x(10.0)
            .y(20.0)
            .width(1.0)
            .height(1.0)
            .build()
    );
}

#[test]
fn non_finite_boxes_snap_to_nothing_rather_than_to_nan() {
    let broken = ResolvedRect::builder()
        .x(f32::NAN)
        .y(0.0)
        .width(10.0)
        .height(10.0)
        .build()
        .snapped_to_texels();
    assert_eq!(broken, ResolvedRect::ZERO);
}
