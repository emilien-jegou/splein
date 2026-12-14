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

    /// The same saturation as `From<f32>`, as a `const fn`, so the spacing types can keep their
    /// `const` builders (`Padding::all(16.0)`) while their fields are still lengths.
    pub const fn saturating(value: f32) -> Self {
        if value.is_finite() && value > 0.0 {
            Self(value)
        } else {
            Self::ZERO
        }
    }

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

    /// At least `floor`, saturated into the type first: a floor that is not a length is zero.
    pub fn at_least(self, floor: f32) -> Self {
        self.max(Self::from(floor))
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
        Self::saturating(value)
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

/// A distance as an author wrote it: in layout points, or in device pixels.
///
/// The two are not two spellings of a float. `8pt` is eight points on every display; `8px` is eight
/// pixels of whatever surface the value lands on, so it is `8 / scale` points and it changes when the
/// window moves to another monitor. Keeping the unit is what lets both be legal without any property
/// having to decide which one it is at the door: the value travels unresolved to the one boundary that
/// knows the display, and [`Self::resolve`] is that boundary.
///
/// This is the shared carrier — [`Inset`](super::spacing::Inset) is a `Length` or a share, and a
/// [`Gap`](super::spacing::Gap) is one or two of them — so the `px` rule is written once, and a
/// property cannot honour it differently from its neighbour.
///
/// A bare number, and a computed one, is points: a device pixel is a spelling an author writes and
/// never a value a program produces.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Length {
    /// A distance in logical points: identical on every display.
    ///
    /// A [`Finite`](super::Finite) rather than a [`Px`] because a length is not always a *size*: a
    /// scroll offset and a pose offset are signed, and `scroll-offset-x=-96` is how a canvas puts
    /// index zero inside its box. Which readers want the sign and which want a non-negative size is
    /// a property of the reader, not of the distance — see [`Self::signed`] and [`Self::resolve`].
    Points(super::Finite),
    /// A distance in device pixels, resolved against the ambient scale when it is needed.
    Pixel(super::Finite),
}

impl Default for Length {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Length {
    /// No distance.
    pub const ZERO: Self = Self::Points(super::Finite::constant(0.0));

    /// A distance in logical points, signing kept and a non-finite number dropped.
    ///
    /// A number that is not a length becomes no distance rather than propagating `NaN` into layout:
    /// the same answer every door in this module gives, and the reason a `-96` survives is that a
    /// *negative distance* is a direction, not a bug.
    pub fn points(points: f32) -> Self {
        Self::Points(non_finite_to_zero(points))
    }

    /// The `const` door, for the spacing types' `const` builders (`Padding::all(16.0)`).
    ///
    /// A non-finite argument is a compile-time error rather than a run-time zero, because the caller
    /// is a `const` — the check is free there and there is nobody to report it to later.
    pub const fn trusted(points: f32) -> Self {
        Self::Points(super::Finite::constant(points))
    }

    /// A distance in device pixels, resolved against the surface when it is needed.
    pub fn pixels(device_pixels: f32) -> Self {
        Self::Pixel(non_finite_to_zero(device_pixels))
    }

    /// The distance in points, **keeping the sign** — what an offset asks for.
    ///
    /// A pose or a scroll position is a displacement, so `-96` means "ninety-six points the other
    /// way" and clamping it to zero would silently pin every canvas to its origin.
    pub fn signed(self) -> f32 {
        match self {
            Self::Points(points) => points.get(),
            Self::Pixel(pixels) => {
                let scale = super::scale_factor();
                let scale = if scale.is_finite() && scale > 0.0 {
                    scale
                } else {
                    1.0
                };
                pixels.get() / scale
            }
        }
    }

    /// The distance in points, as a **size**: non-negative, against the surface it lands on.
    ///
    /// The reader for the properties that measure rather than move — a padding, a gap, a radius, a
    /// type size. A device pixel reads the ambient scale factor, the number the engine publishes
    /// before any layout runs and republishes on a scale change, so `1px` is `1 / scale` points.
    ///
    /// A negative distance resolves to zero here, which is CSS's own answer for a negative padding
    /// and the one that keeps a collapsed box visible as a bug rather than a box with a negative
    /// width. A caller that means a displacement uses [`Self::signed`].
    pub fn resolve(self) -> Px {
        Px::saturating(self.signed())
    }

    /// Whether this states no distance at all.
    pub fn is_zero(self) -> bool {
        self.signed() == 0.0
    }
}

/// A computed number is points: a device pixel is a spelling, not a value.
impl From<f32> for Length {
    fn from(points: f32) -> Self {
        Self::points(points)
    }
}

impl From<Px> for Length {
    fn from(points: Px) -> Self {
        Self::Points(super::Finite::constant(points.get()))
    }
}

/// A length is a distance; a number that is not finite is no distance.
fn non_finite_to_zero(value: f32) -> super::Finite {
    super::Finite::new(value).unwrap_or(super::Finite::constant(0.0))
}

/// The grammar's spelling of a length, saturated into the type layout runs on — the same door
/// [`Inset`](super::spacing::Inset) takes, so an attribute and its runtime twin cannot disagree.
impl From<riode_grammar::length::Measure> for Length {
    fn from(measure: riode_grammar::length::Measure) -> Self {
        match measure {
            riode_grammar::length::Measure::Points(points) => Self::Points(points),
            riode_grammar::length::Measure::Pixels(pixels) => Self::Pixel(pixels),
        }
    }
}

impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Points(points) => write!(f, "{}pt", points.get()),
            Self::Pixel(pixels) => write!(f, "{}px", pixels.get()),
        }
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

    /// A device pixel is the one spelling that changes with the surface, and it changes in exactly
    /// one place: the read of the ambient scale.
    #[test]
    fn a_device_pixel_resolves_against_the_ambient_scale() {
        crate::foundation::set_scale_factor(2.0);
        assert_eq!(Length::pixels(8.0).resolve().get(), 4.0, "8px is 4pt at @2x");
        assert_eq!(Length::from(8.0).resolve().get(), 8.0, "a number is points, always");
        crate::foundation::set_scale_factor(1.0);
        assert_eq!(Length::pixels(8.0).resolve().get(), 8.0);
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
