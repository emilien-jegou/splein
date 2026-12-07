// Responsibility: The engine's one place a count becomes the narrow integer a GPU field holds — a
// draw range, a bind slot, a level index, a duration in nanoseconds.

/// A count as the `u32` a draw range, a census field or a bind index holds.
///
/// Every one of these was `slice.len() as u32`, and every one of them silently wrapped if a
/// frame ever held four billion vertices — a wrapped count draws *fewer* glyphs than asked,
/// from the wrong offset. `u32::MAX` is not a range any backend accepts either, so saturating
/// there is the honest answer: the draw is refused rather than shortened.
pub(crate) fn fitted(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// A byte capacity as the `usize` a `Vec` is sized with.
///
/// The mirror of `fitted`, in the direction where the widening cannot fail on any target this
/// engine builds for: a capacity the buffer pool handed out is a length a `usize` holds.
pub(crate) fn as_len(capacity: u64) -> usize {
    usize::try_from(capacity).unwrap_or(usize::MAX)
}

/// A count as the `u16` a slot, a level or a group index holds.
///
/// The same argument one width down: a plan with more than 65 535 groups is not a plan.
pub(crate) fn small(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

/// A duration in nanoseconds as the `u64` a census field holds.
///
/// `Duration::as_nanos` is a `u128` and the census is a `u64`: 585 years of frame time is the
/// ceiling, which is a long session rather than a wrapped stopwatch.
pub(crate) fn nanos(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// A span computed in `f64` as the whole nanoseconds a census field holds.
///
/// The GPU timestamp conversion: a tick count times a period. A negative or `NaN` span is zero
/// — a stopped clock has not measured anything — and the cast sits behind that clamp with its
/// reason.
pub(crate) fn span(value: f64) -> u64 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(0.0, u64::MAX as f64);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=u64::MAX one line up, so the cast is a floor"
    )]
    let whole = clamped as u64;
    whole
}
