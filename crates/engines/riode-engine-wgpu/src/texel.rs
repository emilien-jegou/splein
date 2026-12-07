// Responsibility: The engine's one place a device-space scalar becomes an integer — a texel offset, a
// pixel coordinate, a coverage byte — rounded the way the caller says and clamped to its target.

/// How a device-space scalar is rounded on its way to an integer.
///
/// Rust's float-to-integer `as` saturates, so which direction the fraction is dropped is the only
/// thing a cast leaves unsaid — and it is the one thing that varies: a rectangle's near edge
/// rounds out, its far edge rounds in, and a size rounds to nearest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rounding {
    /// Toward negative infinity: a near edge covers the pixel it starts in.
    Floor,
    /// Toward positive infinity: a far edge covers the pixel it ends in.
    Ceil,
    /// To the nearest whole number: a size, or a subpixel bin.
    Nearest,
}

impl Rounding {
    /// `value` rounded this way.
    fn apply(self, value: f64) -> f64 {
        match self {
            Self::Floor => value.floor(),
            Self::Ceil => value.ceil(),
            Self::Nearest => value.round(),
        }
    }
}

/// A device-space coordinate as a signed pixel index.
///
/// Saturates at the `i32` ends, which is what the cast would have done; the value this adds is the
/// rounding mode and the `NaN`, which is a coordinate of zero rather than a saturated edge.
pub(crate) fn pixel(value: f32, rounding: Rounding) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = rounding
        .apply(f64::from(value))
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to the i32 range one line up, and no float has a fallible conversion to an integer"
    )]
    let whole = clamped as i32;
    whole
}

/// A device-space coordinate as a texel offset, with anything left of the origin at zero.
///
/// Both bounds stated: a region that runs past its target would otherwise hand a pixel index one
/// past the end to a copy.
pub(crate) fn texel(value: f32, limit: u32, rounding: Rounding) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = rounding.apply(f64::from(value)).clamp(0.0, f64::from(limit));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=limit one line up, so the cast is the rounded value itself"
    )]
    let whole = clamped as u32;
    whole.min(limit)
}

/// The same, for a coordinate with no target to clamp to.
pub(crate) fn offset(value: f32, rounding: Rounding) -> u32 {
    texel(value, u32::MAX, rounding)
}

/// A window's scale factor as the `f32` the engine holds it in.
///
/// A display description is a `f64` and every transform here is `f32`: the narrowing is one
/// place, clamped to the `f32` range, rather than a cast at each door the window comes in by.
pub(crate) fn factor(value: f64) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    let clamped = value.clamp(-(f64::from(f32::MAX)), f64::from(f32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to the f32 range one line up, and no float has a fallible narrowing"
    )]
    let narrowed = clamped as f32;
    narrowed
}

/// A quantized scale as the fixed-point `Q16` field the glyph pipeline keys on.
///
/// One multiply and one rounding, because sixteen sixteenths is one pixel: the value is a
/// raster scale, so a scale past `65535/16` is not a texture any backend accepts.
pub(crate) fn q16(value: f32) -> u16 {
    fixed_point(value, 16.0, u16::MAX)
}

/// `value * factor`, rounded into `0..=limit`.
///
/// The float-to-fixed-point conversions the atlas keys and the slot keys are built from: both
/// are a scale multiplied by a power of two, and both saturate rather than wrap.
pub(crate) fn fixed_point(value: f32, factor: f32, limit: u16) -> u16 {
    if !value.is_finite() || !factor.is_finite() {
        return 0;
    }
    let clamped = (value * factor).round().clamp(0.0, f32::from(limit));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=limit one line up, so the cast is the rounded fixed-point value"
    )]
    let whole = clamped as u16;
    whole.min(limit)
}

/// A coverage in `0..=1` as the byte a coverage bitmap holds.
///
/// Eight bits is the bitmap's own resolution, so the multiply and the rounding are the whole
/// conversion: full coverage is 255, and a value outside the range is the end it runs past.
pub(crate) fn coverage(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    // `f32` throughout: the coverage byte is what the rasterizer's own arithmetic
    // produced, and widening the multiply would change the last bit of it.
    let clamped = (value * 255.0).round().clamp(0.0, 255.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=255 one line up, so the cast is the rounded byte itself"
    )]
    let byte = clamped as u8;
    byte
}
