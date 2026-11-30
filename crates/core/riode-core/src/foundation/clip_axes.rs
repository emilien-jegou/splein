// Responsibility: Which axes a node's clip cuts, so a strip can scroll horizontally and still let a
// shadow escape vertically.
// Single responsibility: The two flags and the truth table that reads them.

use super::geometry::ResolvedRect;

/// The axes one node's clip applies to.
///
/// One value rather than two booleans beside a `clip` bool, because "clip" and "which axes" are the
/// same question asked at different precision: keeping both would be two sources of truth that
/// disagree exactly when someone writes `clip` and `clip_x` on the same box.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClipAxes {
    /// Cut anything outside the box horizontally.
    pub x: bool,
    /// Cut anything outside the box vertically.
    pub y: bool,
}

impl ClipAxes {
    /// Cut nothing: the default, and what `clip=false` means.
    pub const NONE: Self = Self { x: false, y: false };
    /// Cut both axes, which is what `clip` states and what a scroll container needs.
    pub const BOTH: Self = Self { x: true, y: true };
    /// Cut horizontally only.
    pub const X: Self = Self { x: true, y: false };
    /// Cut vertically only.
    pub const Y: Self = Self { x: false, y: true };

    /// Whether either axis is cut. The truthiness every walker that only needs "is there a clip"
    /// asks for.
    pub fn any(self) -> bool {
        self.x || self.y
    }

    /// Whether both axes are cut, i.e. whether the clip is a plain rectangular one.
    pub fn is_both(self) -> bool {
        self.x && self.y
    }

    /// The same value with one axis set. `clip_x={on}` is this, and so is `clip` (both axes).
    pub fn with_axis(mut self, horizontal: bool, on: bool) -> Self {
        if horizontal {
            self.x = on;
        } else {
            self.y = on;
        }
        self
    }

    /// `rect` restricted on the axes this clip covers, unbounded on the ones it does not.
    ///
    /// An unclipped axis is stated as an infinite extent rather than as the parent's: the clip
    /// stack folds several of these, and a finite "parent extent" for an axis nothing cuts is
    /// exactly the bug this feature exists to avoid — a shadow escaping upward from a
    /// horizontally-clipped strip would be cut by the strip's own height.
    pub fn bound(self, rect: &ResolvedRect) -> ResolvedRect {
        ResolvedRect {
            x: if self.x { rect.x } else { f32::NEG_INFINITY },
            y: if self.y { rect.y } else { f32::NEG_INFINITY },
            width: if self.x { rect.width } else { f32::INFINITY },
            height: if self.y { rect.height } else { f32::INFINITY },
        }
    }

    /// `outer` narrowed by `rect` on the axes this clip covers, keeping `outer` on the others.
    pub fn narrow(self, outer: &ResolvedRect, rect: &ResolvedRect) -> ResolvedRect {
        let grown = outer.intersect(rect);
        ResolvedRect {
            x: if self.x { grown.x } else { outer.x },
            y: if self.y { grown.y } else { outer.y },
            width: if self.x { grown.width } else { outer.width },
            height: if self.y { grown.height } else { outer.height },
        }
    }
}

impl From<bool> for ClipAxes {
    fn from(on: bool) -> Self {
        if on {
            Self::BOTH
        } else {
            Self::NONE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::new(x, y, w, h)
    }

    #[test]
    fn one_axis_cuts_and_the_other_does_not() {
        let strip = rect(0.0, 0.0, 200.0, 40.0);
        let bounded = ClipAxes::X.bound(&strip);
        assert_eq!(bounded.x, 0.0);
        assert_eq!(bounded.width, 200.0);
        assert!(bounded.y.is_infinite() && bounded.y < 0.0);
        assert!(bounded.height.is_infinite() && bounded.height > 0.0);
    }

    #[test]
    fn narrowing_keeps_the_uncut_axis_of_the_outer_rect() {
        // A shadow above the strip lives at y = -20; a horizontal clip must not touch it.
        let outer = rect(0.0, -1000.0, 1000.0, 2000.0);
        let strip = rect(0.0, 0.0, 200.0, 40.0);
        let narrowed = ClipAxes::X.narrow(&outer, &strip);
        assert_eq!(narrowed.width, 200.0, "the cut axis follows the strip");
        assert_eq!(narrowed.y, outer.y, "the uncut axis keeps the outer extent");
        assert_eq!(narrowed.height, outer.height);
    }

    #[test]
    fn both_axes_are_a_plain_intersection() {
        let outer = rect(0.0, 0.0, 100.0, 100.0);
        let inner = rect(50.0, -10.0, 100.0, 40.0);
        let narrowed = ClipAxes::BOTH.narrow(&outer, &inner);
        assert_eq!(narrowed, outer.intersect(&inner));
        assert!(ClipAxes::from(true).is_both());
        assert!(!ClipAxes::NONE.any());
        assert!(ClipAxes::Y.any() && !ClipAxes::Y.is_both());
    }

    #[test]
    fn one_axis_can_be_set_without_touching_the_other() {
        let axes = ClipAxes::NONE.with_axis(true, true);
        assert_eq!(axes, ClipAxes::X);
        assert_eq!(axes.with_axis(false, true), ClipAxes::BOTH);
        assert_eq!(axes.with_axis(true, false), ClipAxes::NONE);
    }
}
