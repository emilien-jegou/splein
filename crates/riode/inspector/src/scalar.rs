// Responsibility: The inspector's number conversions — a physical pixel as a logical one, a size as
// a whole pixel, a coverage as a byte — each rounded and clamped in one place.

/// A physical coordinate as the logical one the tree is laid out in.
///
/// The overlay is drawn in physical pixels and the boxes it describes are logical, so every
/// cursor position crosses this boundary. `f64` to `f32` has no fallible narrowing, which is why
/// the cast lives here behind the `f32` range and with its reason.
pub(crate) fn logical(value: f64) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let clamped = value.clamp(-(f64::from(f32::MAX)), f64::from(f32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to the f32 range one line up"
    )]
    let narrowed = clamped as f32;
    narrowed
}

/// A box dimension as the whole device pixel a label quotes.
pub(crate) fn whole(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = f64::from(value).clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to the i32 range one line up, so the cast is the rounded value"
    )]
    let pixels = clamped.round() as i32;
    pixels
}

/// A colour channel in `0..=1` as the byte the swatch holds.
pub(crate) fn byte(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = (value.clamp(0.0, 1.0) * 255.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=1 one line up, so the product is a byte"
    )]
    let scaled = clamped as u8;
    scaled
}
