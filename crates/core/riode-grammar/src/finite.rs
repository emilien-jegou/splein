// Responsibility: The finite-number type every grammar value is built from — a number that cannot
// be `inf` or `NaN`, because the only doors in are the two constructors.

use std::fmt;

/// A number that is neither infinite nor `NaN`.
///
/// `inf` and `NaN` parse as `f32`, and every comparison against them lies:
/// `NaN < 0.0` is false, so a range check passes it, and `elapsed >= duration`
/// is never true for a `NaN` duration, so the node driven by it never finishes.
/// The grammar therefore does not hold a bare `f32` for anything that is later
/// compared, integrated or waited out — it holds a `Finite`, and the two ways
/// to make one ([`Finite::new`] from a computed number, [`text::number`] from a
/// word of the author's string) both refuse.
///
/// [`text::number`]: crate::text::number
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd)]
pub struct Finite(f32);

impl Finite {
    /// `value` if it is finite, else `None` — the door for a number the grammar
    /// computed, such as a spring's stiffness derived from its period.
    pub fn new(value: f32) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    /// A value the author of a `const` has checked by hand.
    ///
    /// `new` is not `const`, and the grammar's defaults are constants, so this
    /// is how they are spelled. The check runs at compile time — a non-finite
    /// argument is a build error, never a run-time panic.
    pub const fn constant(value: f32) -> Self {
        assert!(
            value.is_finite(),
            "a `Finite` constant must be a finite number"
        );
        Self(value)
    }

    /// The number itself.
    pub const fn get(self) -> f32 {
        self.0
    }

    /// This value, clamped to `min..=max`.
    ///
    /// The grammars' own ranges (`opacity` is a fraction) are finite bounds on
    /// a finite value, so the answer is finite without asking again; a bound
    /// that is not a number leaves the value alone rather than poisoning it.
    pub fn clamp(self, min: f32, max: f32) -> Self {
        Self::new(self.0.clamp(min, max)).unwrap_or(self)
    }

    /// This value, or `floor` when it is smaller.
    ///
    /// For the grammars' floors (`ease 0` becomes the smallest real duration).
    /// A non-finite `floor` leaves the value alone rather than poisoning it.
    pub fn at_least(self, floor: f32) -> Self {
        match Self::new(floor) {
            Some(floor) if floor.0 > self.0 => floor,
            _ => self,
        }
    }
}

/// A `Finite` compares against a bare number, so `duration > 0.0` is a range
/// check on a number that cannot be `NaN` — the comparison a `f32` could not
/// make honestly.
impl PartialEq<f32> for Finite {
    fn eq(&self, other: &f32) -> bool {
        self.0 == *other
    }
}

impl PartialOrd<f32> for Finite {
    fn partial_cmp(&self, other: &f32) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(other)
    }
}

impl From<Finite> for f32 {
    fn from(value: Finite) -> Self {
        value.0
    }
}

impl fmt::Display for Finite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod finite_tests {
    use super::*;

    #[test]
    fn a_non_finite_number_has_no_type() {
        assert_eq!(Finite::new(f32::INFINITY), None);
        assert_eq!(Finite::new(f32::NEG_INFINITY), None);
        assert_eq!(Finite::new(f32::NAN), None);
        assert_eq!(Finite::new(-1.5).map(Finite::get), Some(-1.5));
    }

    #[test]
    fn a_floor_lifts_but_never_poisons() {
        let zero = Finite::new(0.0).expect("zero is finite");
        assert_eq!(zero.at_least(f32::EPSILON).get(), f32::EPSILON);
        assert_eq!(zero.at_least(f32::NAN), zero, "a bad floor is no floor");
        assert_eq!(zero.at_least(-1.0), zero, "a smaller floor changes nothing");
    }

    #[test]
    fn a_constant_is_finite_by_construction() {
        assert_eq!(Finite::constant(0.3).get(), 0.3);
        assert_eq!(f32::from(Finite::constant(2.0)), 2.0);
        assert_eq!(Finite::constant(0.5).to_string(), "0.5");
    }
}
