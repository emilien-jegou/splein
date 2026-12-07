// Responsibility: The length newtype and the unbounded-upper variant — one validating door for the
// numbers geometry runs on, so no reader of a dimension has to ask whether it is a length.

use std::fmt;
use std::ops::{Add, Div, Mul, Sub};

/// A length in logical pixels: finite and non-negative, by construction.
///
/// This is the type the tree was missing. `is_finite()` stood 187 times across the workspace, most
/// of them re-asking one question — *is this number a length?* — about a bare `f32` whose answer was
/// fixed at the door it came in by. `Px` answers it once: it has one field, private, and every path
/// to a value passes through [`Px::new`] or a documented saturation.
///
/// The lenient door exists because layout produces `f32` by arithmetic that cannot fail — adding two
/// lengths, halving a width — and threading `Option` through every such expression is worse than
/// naming the fallback once. Prefer [`Px::new`] wherever a value crossed the engine boundary: an
/// authored prop, a parsed attribute, a theme file, a platform callback.
#[derive(Copy, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct Px(f32);

impl Px {
    /// No length at all.
    pub const ZERO: Self = Self(0.0);

    /// A length, or `None` when the number is not one.
    ///
    /// The strict door: `NaN`, both infinities and every negative are rejected rather than
    /// repaired, because a caller holding a `float` it cannot vouch for is a bug at that call site,
    /// not a geometry problem to smooth over here.
    pub fn new(value: f32) -> Option<Self> {
        if value.is_finite() && value >= 0.0 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The number itself, for the arithmetic that still speaks `f32`.
    pub const fn get(self) -> f32 {
        self.0
    }

    /// Whether this is exactly zero.
    pub const fn is_zero(self) -> bool {
        self.0 == 0.0
    }

    /// The smaller of two lengths.
    pub fn min(self, other: Self) -> Self {
        if other.0 < self.0 { other } else { self }
    }

    /// The larger of two lengths.
    pub fn max(self, other: Self) -> Self {
        if other.0 > self.0 { other } else { self }
    }

    /// The same length, scaled, saturated where the product stops being one.
    pub fn scale(self, factor: f32) -> Self {
        Self::from(self.0 * factor)
    }

    /// No more than `ceiling` — which may be unbounded, in which case this length stays.
    ///
    /// The `f32` ceiling is the shape measurement constraints still hand over; it is read through
    /// [`Bound`] so an infinity means "no ceiling" rather than a value to compare against.
    pub fn at_most(self, ceiling: f32) -> Self {
        match Bound::at(ceiling) {
            Bound::At(px) => self.min(px),
            Bound::Unbounded => self,
        }
    }
}

/// Not a length, so not a `Px`: `NaN` and the infinities become [`Px::ZERO`], and a negative becomes
/// zero.
///
/// This is the saturation the doc comment above names. It is the *only* place a caller hands over a
/// number the engine cannot vouch for, and the choice of zero over a clamp to some epsilon is
/// deliberate: a box that collapsed to nothing reads as a layout bug in the first frame, where a
/// silently-floored box reads as a visual quirk nobody investigates.
impl From<f32> for Px {
    fn from(value: f32) -> Self {
        if value.is_finite() && value > 0.0 {
            Self(value)
        } else {
            Self::ZERO
        }
    }
}

/// A length reads as a number with its unit, so a log line or a panic message says what the number
/// is without the reader having to remember which of the tree's many `f32`s it was.
impl fmt::Display for Px {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}px", self.0)
    }
}

impl From<Px> for f32 {
    fn from(px: Px) -> Self {
        px.0
    }
}

impl Add for Px {
    type Output = Self;

    /// Sums saturate: two lengths large enough to overflow are not a length, and the arithmetic
    /// instead of the type is where that is cheapest to correct.
    fn add(self, other: Self) -> Self {
        Self::from(self.0 + other.0)
    }
}

impl Sub for Px {
    type Output = Self;

    /// Differences saturate at zero, because a negative length does not exist: `min(4)` in a box
    /// `2` wide leaves nothing to distribute, not minus two.
    fn sub(self, other: Self) -> Self {
        Self::from(self.0 - other.0)
    }
}

/// A length plus an inset that is still a bare `f32` — a margin, a gap, a border width.
///
/// The bridge exists because the spacing types (`Padding`, `Margin`, `Gap`) are the next slice of
/// D1, not because mixing the two is good: it is one direction only, it saturates like every other
/// `Px` sum, and `spacing.rs` converts the callers off it.
impl Add<f32> for Px {
    type Output = Self;

    fn add(self, other: f32) -> Self {
        Self::from(self.0 + other)
    }
}

/// The reverse of [`Add<f32> for Px`]: a length less an inset, saturated at zero.
impl Sub<f32> for Px {
    type Output = Self;

    fn sub(self, other: f32) -> Self {
        Self::from(self.0 - other)
    }
}

impl Mul<f32> for Px {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::from(self.0 * factor)
    }
}

impl Div<f32> for Px {
    type Output = Self;

    fn div(self, divisor: f32) -> Self {
        Self::from(self.0 / divisor)
    }
}

/// An upper bound on a length: a finite [`Px`], or no bound at all.
///
/// `Px` cannot spell infinity — that is the whole of it — while a measurement constraint genuinely
/// can be unbounded, so the unbounded case is a variant of this enum rather than a sentinel float
/// every reader has to recognise. `constraints.rs` was where the sentinel lived.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum Bound {
    /// At most this many pixels.
    At(Px),
    /// No ceiling at all.
    #[default]
    Unbounded,
}

impl Bound {
    /// A ceiling: `Unbounded` when the number is not one, and zero when it is a negative length.
    ///
    /// The asymmetry is deliberate. `NaN` and the infinities are the "unresolved window size"
    /// spelling, and reading one as `Unbounded` is what the caller meant. A *negative* ceiling is
    /// arithmetic that already went wrong, and reading that as `Unbounded` would let a collapsed
    /// box expand; zero keeps it collapsed, where the bug is visible.
    pub fn at(value: f32) -> Self {
        if value.is_finite() {
            Self::At(Px::from(value))
        } else {
            Self::Unbounded
        }
    }

    /// The ceiling as the float the layout passes compare against; an unbounded ceiling is
    /// `f32::INFINITY`, which is what "no ceiling" means to a `min`.
    pub fn get(self) -> f32 {
        match self {
            Self::At(px) => px.get(),
            Self::Unbounded => f32::INFINITY,
        }
    }

    /// Whether nothing bounds this axis.
    pub const fn is_unbounded(self) -> bool {
        matches!(self, Self::Unbounded)
    }
}

impl From<f32> for Bound {
    fn from(value: f32) -> Self {
        Self::at(value)
    }
}

impl From<Px> for Bound {
    fn from(px: Px) -> Self {
        Self::At(px)
    }
}

#[cfg(test)]
mod units_tests {
    use super::*;

    /// The finding D1 rests on: the strict door refuses what is not a length, instead of handing a
    /// reader an infinity to recognise.
    #[test]
    fn only_a_length_gets_through_the_strict_door() {
        assert_eq!(Px::new(12.0).map(Px::get), Some(12.0));
        assert_eq!(Px::new(0.0).map(Px::get), Some(0.0));
        for refused in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
            assert_eq!(Px::new(refused), None, "{refused} is not a length");
        }
    }

    /// The lenient door saturates, and it saturates to zero rather than to an epsilon: a collapsed
    /// box is a visible bug, a floored one is not.
    #[test]
    fn the_lenient_door_collapses_what_is_not_a_length() {
        assert_eq!(f32::from(Px::from(f32::NAN)), 0.0);
        assert_eq!(f32::from(Px::from(f32::INFINITY)), 0.0);
        assert_eq!(f32::from(Px::from(-3.0)), 0.0);
        assert_eq!(f32::from(Px::from(3.0)), 3.0);
    }

    #[test]
    fn arithmetic_stays_inside_the_type() {
        let four = Px::new(4.0).unwrap();
        let two = Px::new(2.0).unwrap();
        assert_eq!((four - two).get(), 2.0);
        assert_eq!((two - four).get(), 0.0, "a negative length is not a thing");
        assert_eq!((two + two).get(), 4.0);
        assert_eq!((two * 3.0).get(), 6.0);
        assert_eq!((Px::from(f32::MAX) + Px::from(f32::MAX)).get(), 0.0, "an overflow is not a length either");
    }

    /// `Bound` is the sentinel's replacement: "no ceiling" is a variant, not a float a reader has to
    /// test for.
    #[test]
    fn a_bound_is_a_variant_not_an_infinity() {
        assert_eq!(Bound::at(400.0), Bound::At(Px::new(400.0).unwrap()));
        assert_eq!(Bound::at(400.0).get(), 400.0);
        assert_eq!(Bound::at(f32::INFINITY), Bound::Unbounded);
        assert_eq!(Bound::at(f32::NAN), Bound::Unbounded);
        assert_eq!(Bound::at(-40.0), Bound::At(Px::ZERO), "a negative ceiling keeps the box collapsed");
        assert_eq!(Bound::Unbounded.get(), f32::INFINITY);
        assert!(Bound::default().is_unbounded());
    }
}
