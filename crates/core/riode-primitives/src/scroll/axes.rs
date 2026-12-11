// Responsibility: The scroll axis set — which channels a viewport moves, and the flow its content takes.

use riode_core::foundation::Direction;

use super::ScrollAxis;

/// Which axes a scroll viewport may move along.
///
/// The scroll counterpart of `ClipAxes`, and deliberately the same shape: two independent booleans,
/// because "which way may this move" and "which way does this cut" answer the same grid of
/// questions. One `Direction` could not state the middle of that grid — a trackpad pans both ways
/// in a single gesture — which is exactly why `axis="both"` used to be a word with nothing behind
/// it: the enum had a third value and the box had only two.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScrollAxes {
    /// Move horizontally.
    pub x: bool,
    /// Move vertically.
    pub y: bool,
}

impl ScrollAxes {
    /// Move nowhere: a box that clips its content but is not a viewport.
    pub const NONE: Self = Self {
        x: false,
        y: false,
    };
    /// Move horizontally only.
    pub const X: Self = Self {
        x: true,
        y: false,
    };
    /// Move vertically only.
    pub const Y: Self = Self {
        x: false,
        y: true,
    };
    /// Move both ways: one gesture may steer both offsets at once.
    pub const BOTH: Self = Self {
        x: true,
        y: true,
    };

    /// Whether either axis may move.
    pub fn any(self) -> bool {
        self.x || self.y
    }

    /// Whether both axes may move.
    pub fn is_both(self) -> bool {
        self.x && self.y
    }

    /// The same set with one axis switched on or off. `horizontal` picks the axis, so this is the
    /// one call a per-axis lock needs.
    pub fn with_axis(mut self, horizontal: bool, on: bool) -> Self {
        if horizontal {
            self.x = on;
        } else {
            self.y = on;
        }
        self
    }

    /// Whether this set moves along `horizontal`'s axis.
    pub fn allows(self, horizontal: bool) -> bool {
        if horizontal {
            self.x
        } else {
            self.y
        }
    }

    /// The content's main axis — the flow its children take.
    ///
    /// Vertical wins whenever it is enabled: a viewport that moves both ways is a page, and a page
    /// flows down, with the sideways pan as the exception rather than the default. A set that moves
    /// horizontally, or not at all, flows as a row — which is `<g>`'s own default — so `axis="none"`
    /// and `axis="horizontal"` agree on the flow and differ only in whether it scrolls.
    pub fn main(self) -> Direction {
        if self.y {
            Direction::Vertical
        } else {
            Direction::Horizontal
        }
    }
}

impl From<ScrollAxis> for ScrollAxes {
    fn from(axis: ScrollAxis) -> Self {
        match axis {
            ScrollAxis::Vertical => Self::Y,
            ScrollAxis::Horizontal => Self::X,
            ScrollAxis::Both => Self::BOTH,
            ScrollAxis::None => Self::NONE,
        }
    }
}

impl From<Direction> for ScrollAxes {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Vertical => Self::Y,
            Direction::Horizontal => Self::X,
        }
    }
}

#[cfg(test)]
#[path = "axes_tests.rs"]
mod axes_tests;
