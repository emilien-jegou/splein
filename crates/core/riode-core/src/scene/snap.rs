// Single responsibility: shared quantization and conservative expansion.
//
// These are placement/raster *inputs* every backend must agree on: glyph
// subpixel bins and the outward integerization used for damage and clips.
// They are pure and parameterized by the device inputs each engine supplies.

use crate::foundation::narrow::{self, Rounding};
use crate::foundation::{ResolvedRect, Transform};

/// Whether the transform carries scale or skew: snapped placement is only
/// valid for translation-only transforms (fractional coverage is correct
/// under scale/skew, and motion smoothness outranks static crispness there).
#[inline(always)]
pub fn has_scale_or_skew(t: &Transform) -> bool {
    t.a != 1.0 || t.d != 1.0 || t.b != 0.0 || t.c != 0.0
}

/// Splits a device position into `(integer base, subpixel quantum)` over
/// `quanta` bins, wrapping `q == quanta` into `base + 1`.
///
/// The bin count is a `u8` and the arithmetic widens it, so a quantum can never be
/// confused with a coordinate: the old signature took it as an `f32` and then cast it
/// back to compare against a bin index.
#[inline(always)]
fn quantize_nths(pos: f32, quanta: u8) -> (i32, u8) {
    let base = narrow::signed(pos, Rounding::Floor);
    let bins = narrow::signed((pos - pos.floor()) * f32::from(quanta), Rounding::Nearest);
    if bins >= i32::from(quanta) {
        return (base.saturating_add(1), 0);
    }
    (base, u8::try_from(bins.max(0)).unwrap_or(quanta))
}

/// X quantum: quarters (≤1/8px snap).
#[inline(always)]
pub fn quantize_quarter(pos: f32) -> (i32, u8) {
    quantize_nths(pos, 4)
}

/// Y subpixel quanta per pixel — the single switch for the whole glyph
/// pipeline (quantization, slot keys, raster offsets, placement back-out
/// all derive from this). Supported values:
/// - `8` = eighths (≤1/16px snap; sharpest, 32 slots/glyph),
/// - `4` = quarters (≤1/8px snap, 16 slots/glyph),
/// - `2` = halves (≤1/4px snap, 8 slots/glyph; fastest warmup).
///   Must stay a power of two ≤ 8: slot keys mask with `QUANTA - 1` and the
///   legacy phase packs Y above the 2 X bits.
pub const GLYPH_QUANTA_Y: u8 = 4;

/// Y quantum: `GLYPH_QUANTA_Y` bins per pixel.
#[inline(always)]
pub fn quantize_y(pos: f32) -> (i32, u8) {
    quantize_nths(pos, GLYPH_QUANTA_Y)
}

/// Expands a rect outward to integer pixels (conservative for damage/cull).
#[inline(always)]
pub fn integerize_damage(rect: &ResolvedRect) -> ResolvedRect {
    let x0 = rect.x.floor();
    let y0 = rect.y.floor();
    ResolvedRect::builder()
        .x(x0)
        .y(y0)
        .width((rect.right().ceil() - x0).max(0.0))
        .height((rect.bottom().ceil() - y0).max(0.0))
        .build()
}

/// A rect whose edges sit on the device grid, expressed in the space it arrived in.
///
/// **Nearest edge, per axis** — AppKit's `backingAlignedRect(_:options:.alignAllEdgesNearest)`, and
/// the reason it is not simply "multiply by the scale": a 1pt rule that starts at 8.3 logical points
/// is one and a half device pixels wide at `@1.5`, and drawing it from 12.45 to 13.95 covers two
/// pixels at 45% and 95% instead of one crisp column. Moving both edges to the nearest whole pixel
/// costs half a pixel of position and buys every straight edge in the interface.
///
/// It is applied to what is **painted**, never to what is laid out: `ResolvedRect`s, glyph positions
/// and hit-testing stay continuous, because a snapped layout would move text off its bearings and
/// make a fractional animation stutter. One box aligns once — its fill, its side rules and its layer
/// region all derive from the answer — so two boxes that share a logical edge land on the same device
/// pixel and the seam closes for free.
///
/// What does **not** derive from it, deliberately: a clip, which is expanded *outward* by
/// [`integerize_damage`] so a clip can only ever be conservative — an aligned clip would cut a
/// fraction of a pixel off the paint it is meant to contain; glyphs, which are placed at a subpixel
/// quantum instead; and image quads and vector paths, which are sampled or tessellated rather than
/// stamped, so moving their corners to a whole pixel would shift a photograph and tear a curve.
///
/// A scale that is not a positive finite number is a surface that reported nonsense; the rect is
/// returned untouched rather than collapsed.
#[inline(always)]
pub fn align_to_device(rect: &ResolvedRect, scale: f32) -> ResolvedRect {
    if !(scale.is_finite() && scale > 0.0) {
        return *rect;
    }
    let device = align_device_rect(
        &ResolvedRect::builder()
            .x(rect.x * scale)
            .y(rect.y * scale)
            .width(rect.width * scale)
            .height(rect.height * scale)
            .build(),
    );
    ResolvedRect::builder()
        .x(device.x / scale)
        .y(device.y / scale)
        .width(device.width / scale)
        .height(device.height / scale)
        .build()
}

/// The same rule in the space the pixels are actually in: each edge to the nearest whole device
/// pixel.
///
/// This is the door a backend calls, because it already has the transformed rect and dividing by
/// the scale only to multiply again loses the integer it just chose — a snapped edge of `5` comes
/// back as `4.9999998` and the damage band below it grows a pixel. Expressed here rather than in the
/// engine so the rule is one function, and so damage can assert against it.
#[inline(always)]
pub fn align_device_rect(rect: &ResolvedRect) -> ResolvedRect {
    let x0 = rect.x.round();
    let y0 = rect.y.round();
    // The far edges are snapped in their own right, not derived from a snapped width: a sub-pixel
    // box collapses to nothing, and rounding its two edges independently is what keeps it nothing.
    let x1 = rect.right().round().max(x0);
    let y1 = rect.bottom().round().max(y0);
    ResolvedRect::builder()
        .x(x0)
        .y(y0)
        .width(x1 - x0)
        .height(y1 - y0)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantization_saturates_for_extreme_positions() {
        assert_eq!(quantize_quarter(f32::MAX), (i32::MAX, 0));
        assert_eq!(quantize_quarter(f32::MIN), (i32::MIN, 0));
    }

    /// One device pixel of paint, whatever the surface says.
    ///
    /// A rule written `1px` is `1 / dsf` points, so its device height is one pixel at every scale —
    /// and after alignment it is exactly one pixel tall and starts on a whole one, which is the
    /// whole claim `align_to_device` exists to make. A rule written `1pt` is deliberately not this
    /// test: it is one pixel at `@1x` and one and a half at `@1.5`, which is what a point means.
    #[test]
    fn a_one_pixel_rule_is_one_device_pixel_at_every_scale() {
        let one = crate::foundation::Measure::parse("1px", crate::foundation::Bare::Pixels)
            .expect("a device pixel");
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
            let points = one.points(scale);
            // The rule as the engine has it when it paints: the box's device rect.
            let device = ResolvedRect::builder()
                .x(0.0)
                .y(8.3 * scale)
                .width(40.0 * scale)
                .height(points * scale)
                .build();
            let aligned = align_device_rect(&device);
            assert_eq!(
                aligned.height, 1.0,
                "at dsf {scale} a 1px rule is {} device pixels tall",
                aligned.height
            );
            assert_eq!(
                aligned.y.fract(),
                0.0,
                "at dsf {scale} it starts on a pixel"
            );
            assert_eq!(
                aligned.bottom().fract(),
                0.0,
                "at dsf {scale} it ends on a pixel"
            );
            // And the logical door agrees: the box it hands back is the same one device pixel.
            let via_logical = align_to_device(
                &ResolvedRect::builder()
                    .x(0.0)
                    .y(8.3)
                    .width(40.0)
                    .height(points)
                    .build(),
                scale,
            );
            assert!(
                (via_logical.height * scale - 1.0).abs() < 1e-4,
                "at dsf {scale} the logical door is {} device pixels tall",
                via_logical.height * scale
            );
        }
    }

    /// Two boxes flush against each other: the shared logical edge is one device edge, so no
    /// background shows through the join.
    ///
    /// The two sides round the *same number*, which is the reason the function is symmetric and the
    /// reason it snaps each edge in its own right rather than snapping a width.
    #[test]
    fn two_boxes_that_share_a_logical_edge_share_one_device_edge() {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let seam = 10.26_f32;
            let left = align_to_device(
                &ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(seam)
                    .height(20.0)
                    .build(),
                scale,
            );
            let right = align_to_device(
                &ResolvedRect::builder()
                    .x(seam)
                    .y(0.0)
                    .width(20.0)
                    .height(20.0)
                    .build(),
                scale,
            );
            assert_eq!(
                left.right(),
                right.x,
                "at dsf {scale} the seam split into two edges"
            );
            assert_eq!((left.right() * scale).fract(), 0.0);
        }
    }

    /// The damage band an aligned rect asks for is the rect itself: a snapped edge cannot paint one
    /// pixel outside what was invalidated, which is the ghost this pairing exists to prevent.
    ///
    /// In device space, which is where both are used — the engine aligns the transformed rect and
    /// the damage pass rounds the same numbers, so the two agree exactly rather than to within a
    /// division.
    #[test]
    fn an_aligned_rect_is_already_the_damage_band_it_asks_for() {
        for raw in [
            ResolvedRect::builder()
                .x(3.4)
                .y(8.3)
                .width(11.7)
                .height(0.6667)
                .build(),
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(1440.5)
                .height(900.5)
                .build(),
            ResolvedRect::builder()
                .x(-2.6)
                .y(7.5)
                .width(0.4)
                .height(0.4)
                .build(),
        ] {
            let aligned = align_device_rect(&raw);
            assert_eq!(
                integerize_damage(&aligned),
                aligned,
                "the damage band grew past the paint for {raw:?}"
            );
        }
        // And the logical door lands on the same device edges as the device door.
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let raw = ResolvedRect::builder()
                .x(3.4)
                .y(8.3)
                .width(11.7)
                .height(0.6667)
                .build();
            let via_logical = align_to_device(&raw, scale);
            let expected = align_device_rect(
                &ResolvedRect::builder()
                    .x(raw.x * scale)
                    .y(raw.y * scale)
                    .width(raw.width * scale)
                    .height(raw.height * scale)
                    .build(),
            );
            assert!(
                (via_logical.x * scale - expected.x).abs() < 1e-4,
                "x at {scale}"
            );
            assert!(
                (via_logical.y * scale - expected.y).abs() < 1e-4,
                "y at {scale}"
            );
            assert!(
                ((via_logical.right() - via_logical.x) * scale - expected.width).abs() < 1e-4,
                "width at {scale}"
            );
        }
    }

    /// A surface that reports a nonsense scale leaves the rect alone rather than collapsing it to
    /// zero — the same fallback the engine applies to a surface with no scale factor at all.
    #[test]
    fn a_nonsense_scale_is_not_applied() {
        let rect = ResolvedRect::builder()
            .x(1.3)
            .y(2.7)
            .width(10.0)
            .height(20.0)
            .build();
        for scale in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(align_to_device(&rect, scale), rect, "scale {scale}");
        }
    }
}
