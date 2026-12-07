// Responsibility: The one place a device-space scalar becomes an integer — a pixel coordinate, a
// tile index, a size — rounded toward the edge it belongs to and saturated instead of wrapped.

/// How a device-space coordinate is rounded on its way to an integer.
///
/// A damage rectangle's near edge rounds *out* and its far edge rounds *in*, so which
/// direction a conversion takes is the caller's answer, not the helper's — and it is the
/// only thing that varies between the dozens of conversions in the render path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rounding {
    /// Toward negative infinity: a near edge covers the pixel it starts in.
    Floor,
    /// Toward positive infinity: a far edge covers the pixel it ends in.
    Ceil,
    /// To the nearest whole number: a size that is not a coordinate.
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

/// A count of things as the `usize` a collection is indexed with.
///
/// A track count, a sample count: the same clamp as `whole`, one width up, because the
/// collection it indexes is a `usize` and the number that produced it was a `f64`.
pub(crate) fn len(value: f64, rounding: Rounding) -> usize {
    if !value.is_finite() {
        return 0;
    }
    let clamped = rounding.apply(value).clamp(0.0, usize::MAX as f64);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=usize::MAX one line up, so the cast is the rounded value"
    )]
    let whole = clamped as usize;
    whole
}

/// A duration in nanoseconds as the `u64` a profiling field holds.
///
/// `Duration::as_nanos` is a `u128` and every counter here is a `u64`: 585 years of frame
/// time is the ceiling, which is a long session rather than a wrapped stopwatch.
pub(crate) fn nanos(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// A window's scale factor, or any display quantity, as the `f32` the tree holds it in.
///
/// A winit scale factor is a `f64` and every transform here is `f32`. The narrowing is one
/// place, clamped to the `f32` range, instead of a cast at each door a window comes in by.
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

/// A device-space coordinate as a whole signed number.
///
/// Rust's float-to-integer `as` already saturates, so this is not about wrapping: what the
/// cast does not say is *how* the fraction is dropped, and a near edge, a far edge and a size
/// want three different answers. Naming the rounding here is what stops one call site from
/// inheriting another's; `NaN` is zero, which is what `as` gives too, and the clamp is the
/// `i32` range the cast would have saturated at anyway.
pub(crate) fn signed(value: f32, rounding: Rounding) -> i32 {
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

/// A device-space coordinate as a whole unsigned number, with anything left of zero at zero.
pub(crate) fn whole(value: f32, rounding: Rounding) -> u32 {
    bounded(value, u32::MAX, rounding)
}

/// A device-space coordinate as a whole unsigned number no larger than `limit`.
///
/// Both bounds in one place: a rectangle's far edge is clamped to the target it is drawn into,
/// which is what keeps a damage tile inside a frame. The bound is stated rather than inherited
/// from the cast, because the cast's own answer for a rectangle past the target is the
/// target's size — a pixel index one past the end.
pub(crate) fn bounded(value: f32, limit: u32, rounding: Rounding) -> u32 {
    counted(f64::from(value), limit, rounding)
}

/// The same, for a value already in `f64` — a logical size divided by the window's scale.
///
/// The door is one function deep whichever width the caller holds the value in, so a window
/// size and a damage rectangle are narrowed by the same two bounds.
pub(crate) fn counted(value: f64, limit: u32, rounding: Rounding) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = rounding.apply(value).clamp(0.0, f64::from(limit));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=limit one line up, so the cast is the rounded value itself"
    )]
    let whole = clamped as u32;
    whole.min(limit)
}
