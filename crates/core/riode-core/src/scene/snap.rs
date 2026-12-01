// Single responsibility: shared quantization and conservative expansion.
//
// These are placement/raster *inputs* every backend must agree on: glyph
// subpixel bins and the outward integerization used for damage and clips.
// They are pure and parameterized by the device inputs each engine supplies.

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
#[inline(always)]
fn quantize_nths(pos: f32, quanta: f32) -> (i32, u8) {
    let base = pos.floor();
    let mut q = ((pos - base) * quanta).round() as i32;
    let mut b = base as i32;
    if q >= quanta as i32 {
        b = b.saturating_add(1);
        q = 0;
    }
    (b, q.max(0) as u8)
}

/// X quantum: quarters (≤1/8px snap).
#[inline(always)]
pub fn quantize_quarter(pos: f32) -> (i32, u8) {
    quantize_nths(pos, 4.0)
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
    quantize_nths(pos, GLYPH_QUANTA_Y as f32)
}

/// Expands a rect outward to integer pixels (conservative for damage/cull).
#[inline(always)]
pub fn integerize_damage(rect: &ResolvedRect) -> ResolvedRect {
    let x0 = rect.x.floor();
    let y0 = rect.y.floor();
    ResolvedRect::new(
        x0,
        y0,
        (rect.right().ceil() - x0).max(0.0),
        (rect.bottom().ceil() - y0).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantization_saturates_for_extreme_positions() {
        assert_eq!(quantize_quarter(f32::MAX), (i32::MAX, 0));
        assert_eq!(quantize_quarter(f32::MIN), (i32::MIN, 0));
    }
}
