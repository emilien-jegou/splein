// Single responsibility: Measurement constraints, definiteness checks, and panic-safe clamping.

use super::units::{Bound, Px};

/// Two-dimensional bounding box constraints for layout measurement passes.
///
/// The fields stay `f32` because the layout passes do arithmetic with them by the million; what
/// changed is that no *constructor* can install a number that is not a length. A floor is a [`Px`],
/// a ceiling is a [`Bound`], so "the maximum is NaN" and "the minimum is negative" stopped being
/// states this type can be in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Constraints {
    /// Lower horizontal dimension bound in pixels.
    pub min_width: f32,
    /// Upper horizontal dimension bound in pixels.
    pub max_width: f32,
    /// Lower vertical dimension bound in pixels.
    pub min_height: f32,
    /// Upper vertical dimension bound in pixels.
    pub max_height: f32,
}

impl Constraints {
    /// The same offer with a box's padding taken off — the content box that padding leaves.
    ///
    /// `pad` arrives resolved: a share in it was a fraction of *this* offer's inline size, which is
    /// the caller's to resolve because only it knows the containing block.
    pub fn inset_by(&self, pad: super::spacing::Padding) -> Self {
        Self {
            min_width: (self.min_width - pad.horizontal(None)).max(0.0),
            max_width: (self.max_width - pad.horizontal(None)).max(0.0),
            min_height: (self.min_height - pad.vertical(None)).max(0.0),
            max_height: (self.max_height - pad.vertical(None)).max(0.0),
        }
    }
}

impl Constraints {
    /// Completely unbounded measurement constraints.
    pub const UNCONSTRAINED: Self = Self {
        min_width: 0.0,
        max_width: f32::INFINITY,
        min_height: 0.0,
        max_height: f32::INFINITY,
    };

    /// Loose constraints with bounded maxima and zero minima.
    ///
    /// A ceiling that is not a length — `f32::INFINITY`, a `NaN` from an unresolved window size —
    /// is [`Bound::Unbounded`], which is what the caller meant.
    pub fn loose(max_width: impl Into<Bound>, max_height: impl Into<Bound>) -> Self {
        Self {
            min_width: 0.0,
            max_width: max_width.into().get(),
            min_height: 0.0,
            max_height: max_height.into().get(),
        }
    }

    /// Tight constraints enforcing exact width and height dimensions.
    pub fn tight(width: impl Into<Px>, height: impl Into<Px>) -> Self {
        let w = width.into().get();
        let h = height.into().get();
        Self {
            min_width: w,
            max_width: w,
            min_height: h,
            max_height: h,
        }
    }

    /// Exact width with unbounded height, for measuring main size at a known cross size.
    pub fn tight_width(width: impl Into<Px>) -> Self {
        let w = width.into().get();
        Self {
            min_width: w,
            max_width: w,
            min_height: 0.0,
            max_height: f32::INFINITY,
        }
    }

    /// Whether width is constrained to a single exact dimension.
    pub fn is_tight_width(&self) -> bool {
        self.min_width >= self.max_width
    }

    /// Whether height is constrained to a single exact dimension.
    pub fn is_tight_height(&self) -> bool {
        self.min_height >= self.max_height
    }

    /// The horizontal bounds as the pair a clamp needs, normalised once.
    ///
    /// A floor that is not a length is a zero floor; a ceiling that is not one is no ceiling; and a
    /// ceiling below its floor is the floor, so an inverted pair shrinks to nothing instead of
    /// panicking inside `f32::clamp`.
    fn width_range(&self) -> (f32, f32) {
        let min = Px::from(self.min_width).get();
        let max = match Bound::at(self.max_width) {
            Bound::At(px) => px.max(Px::from(min)).get(),
            Bound::Unbounded => f32::INFINITY,
        };
        (min, max)
    }

    /// The vertical twin of [`Self::width_range`].
    fn height_range(&self) -> (f32, f32) {
        let min = Px::from(self.min_height).get();
        let max = match Bound::at(self.max_height) {
            Bound::At(px) => px.max(Px::from(min)).get(),
            Bound::Unbounded => f32::INFINITY,
        };
        (min, max)
    }

    /// Clamps horizontal dimension within bounds without panic on inverted bounds or NaN.
    ///
    /// The `w` gate is the one this module keeps, and it is not the same question the constructors
    /// answer: `w` is *measured content*, the single input no type here can vouch for — a leaf that
    /// divides by a zero intrinsic size can still hand back a `NaN`. When leaves return a `Px`
    /// (the rest of D1) even this gate goes.
    pub fn clamp_width(&self, w: f32) -> f32 {
        let (min, max) = self.width_range();
        let val = Px::from(w).get().max(min);
        val.clamp(min, max)
    }

    /// Clamps vertical dimension within bounds without panic on inverted bounds or NaN.
    pub fn clamp_height(&self, h: f32) -> f32 {
        let (min, max) = self.height_range();
        let val = Px::from(h).get().max(min);
        val.clamp(min, max)
    }
}

/// Natural bounding size calculated by content without parent expansion.
///
/// Both sides are a [`Px`]: content is the one measurement the engine does not control — a leaf's
/// arithmetic can divide by a zero intrinsic size — so the *report* is where the poison stops. A
/// leaf that measured `NaN` reports a zero side through [`Px`]'s saturation, and every reader
/// downstream (`clamp_width`, `resolve_axis`, the wrap pass) is arithmetic on a length it can trust.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct IntrinsicSize {
    /// Intrinsic horizontal dimension.
    pub width: Px,
    /// Intrinsic vertical dimension.
    pub height: Px,
}

impl IntrinsicSize {
    /// A content size stated in lengths.
    pub const fn of(width: Px, height: Px) -> Self {
        Self { width, height }
    }
}

/// Intermediate desired size requested by a layout node.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct DesiredSize {
    /// Desired horizontal dimension.
    pub width: Px,
    /// Desired vertical dimension.
    pub height: Px,
}

impl DesiredSize {
    /// The validating twin of [`IntrinsicSize::of`].
    pub const fn of(width: Px, height: Px) -> Self {
        Self { width, height }
    }
}

#[cfg(test)]
mod constraints_tests {
    use super::*;

    /// The old gates in this file, asserted as values instead of branches: no constructor can be
    /// talked into a negative floor or a `NaN` ceiling.
    #[test]
    fn no_constructor_installs_a_number_that_is_not_a_length() {
        let loose = Constraints::loose(-40.0, f32::NAN);
        assert_eq!((loose.min_width, loose.max_width), (0.0, 0.0), "a negative ceiling collapses the box");
        assert_eq!(Constraints::loose(f32::INFINITY, 600.0).max_width, f32::INFINITY, "an unresolved window is no ceiling");
        let tight = Constraints::tight(-1.0, f32::INFINITY);
        assert_eq!((tight.min_width, tight.max_width), (0.0, 0.0));
        assert_eq!(Constraints::tight_width(f32::NAN).max_width, 0.0);
        assert_eq!(Constraints::UNCONSTRAINED.max_height, f32::INFINITY);
    }

    #[test]
    fn a_clamp_never_panics_and_never_returns_a_non_length() {
        let inverted = Constraints {
            min_width: 300.0,
            max_width: 100.0,
            min_height: f32::NAN,
            max_height: f32::NAN,
        };
        assert_eq!(inverted.clamp_width(200.0), 300.0, "an inverted pair shrinks to its floor");
        assert_eq!(inverted.clamp_height(f32::NAN), 0.0);
        assert_eq!(Constraints::UNCONSTRAINED.clamp_width(f32::NAN), 0.0);
        assert_eq!(Constraints::loose(400.0, 400.0).clamp_width(900.0), 400.0);
    }
}
