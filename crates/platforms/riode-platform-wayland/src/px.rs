// Responsibility: The two conversions a protocol call needs and Rust will not do silently — a
// logical scalar to a device one, and a device scalar to the integer a compositor takes.

//! `smithay-client-toolkit` hands coordinates as `f64` and rectangles as `i32`; riode's geometry is
//! `f32` in logical px. Every one of those crossings is the same two questions, so they live here
//! rather than as a `as` at each call site — where the cast is invisible, and where a wrap draws a
//! blur in the wrong place on a screen larger than a million pixels.

/// A protocol scalar as the `f32` riode's geometry is in.
///
/// The narrowing is the protocol's own precision rather than a decision: a compositor reports a
/// pointer to a fraction of a pixel, and `f32` represents every such fraction exactly at the
/// coordinates a screen has. A number that is not finite is not a position — it becomes `0.0`,
/// which a view can survive, instead of `NaN`, which poisons every rect it touches.
pub(crate) fn scalar(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a screen coordinate: f32 represents every pixel fraction exactly, and a display is far inside its range"
    )]
    let narrowed = value as f32;
    if narrowed.is_finite() {
        narrowed
    } else {
        0.0
    }
}

/// Which edge a coordinate belongs to, which is what decides where it rounds.
///
/// A rectangle's near edge rounds out and its far edge rounds in, so the direction is the caller's
/// answer — the same rule core's damage pass states for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    /// Toward negative infinity: the near edge of a box covers the pixel it starts in.
    Near,
    /// Toward positive infinity: the far edge covers the pixel it ends in.
    Far,
}

/// A device scalar as the integer the protocol takes, **saturated** rather than wrapped.
///
/// A compositor rectangle is `i32`, and a texture coordinate that overflowed it would be a blur the
/// size of a monitor. Saturating is the honest answer: the region stops growing, which is what a
/// region bigger than the protocol can express means anyway.
pub(crate) fn whole(value: f32, edge: Edge) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = match edge {
        Edge::Near => value.floor(),
        Edge::Far => value.ceil(),
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped into i32's range on this line, so the cast cannot truncate or wrap"
    )]
    let saturated = rounded.clamp(i32::MIN as f32, i32::MAX as f32) as i32;
    saturated
}

#[cfg(test)]
mod tests {
    use super::{scalar, whole, Edge};

    /// A non-finite scalar is not a position: it becomes the origin rather than a `NaN` that spreads
    /// through every rect derived from it.
    #[test]
    fn a_nonsense_scalar_is_the_origin() {
        assert_eq!(scalar(f64::NAN), 0.0);
        assert_eq!(scalar(f64::INFINITY), 0.0);
        assert_eq!(scalar(-2.5), -2.5, "a real coordinate is kept as it is");
    }

    /// The two edges round opposite ways, which is what keeps a damage box covering its pixels.
    #[test]
    fn an_edge_rounds_the_way_it_covers() {
        assert_eq!(whole(3.2, Edge::Near), 3);
        assert_eq!(whole(3.2, Edge::Far), 4);
        assert_eq!(whole(-3.2, Edge::Near), -4, "a negative near edge rounds down");
        assert_eq!(whole(-3.2, Edge::Far), -3);
    }

    /// A coordinate past the protocol's range saturates: the region stops growing instead of
    /// wrapping to the opposite corner of the screen.
    #[test]
    fn an_enormous_coordinate_saturates() {
        assert_eq!(whole(f32::MAX, Edge::Far), i32::MAX);
        assert_eq!(whole(f32::MIN, Edge::Near), i32::MIN);
        assert_eq!(whole(f32::NAN, Edge::Near), 0);
    }
}
