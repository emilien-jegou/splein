// Responsibility: The editing arithmetic — which corner a handle drags, the corner that holds still,
// and the box that spans the two.

//! Pure functions over [`Placed`], because a resize is geometry and nothing else: the handlers that
//! call these own the state, and the numbers are testable without a tree.

use riode::prelude::*;

use super::chrome::MIN_EXTENT;
use super::shapes::Placed;

/// One corner of a shape's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    /// Up and left.
    TopLeft,
    /// Up and right.
    TopRight,
    /// Down and left.
    BottomLeft,
    /// Down and right.
    BottomRight,
}

impl Corner {
    /// Every corner, in the order the handles are laid out.
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// This corner's position in world units.
    pub fn at(self, shape: &Placed) -> WorldPoint {
        let x = match self {
            Self::TopLeft | Self::BottomLeft => shape.x,
            Self::TopRight | Self::BottomRight => shape.x + shape.w,
        };
        let y = match self {
            Self::TopLeft | Self::TopRight => shape.y,
            Self::BottomLeft | Self::BottomRight => shape.y + shape.h,
        };
        WorldPoint::new(x, y)
    }

    /// The corner that holds still while this one is dragged.
    pub fn opposite(self) -> Self {
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::TopRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopRight,
            Self::BottomRight => Self::TopLeft,
        }
    }
}

/// Where a resize started: which shape, and the corner that anchors it.
///
/// The anchor is a *world point captured at drag start*, not a corner name read again later: a shape
/// that has already been resized has new corners, and reading the opposite one mid-drag would let the
/// anchor drift with the box it is supposed to be holding.
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    /// The shape being resized.
    pub index: usize,
    /// The corner that stays put, in world units.
    pub anchor: WorldPoint,
}

/// The box spanning `anchor` and `pointer`, at least [`MIN_EXTENT`] on each axis.
///
/// The floor grows away from the anchor rather than centring on the pointer, so a box dragged past
/// zero width stops at the minimum instead of flipping through it — the difference between a shape
/// that refuses to collapse and one that turns inside out under the pointer.
pub fn boxed(anchor: WorldPoint, pointer: WorldPoint) -> (f64, f64, f64, f64) {
    let (x, w) = span(anchor.x, pointer.x);
    let (y, h) = span(anchor.y, pointer.y);
    (x, y, w, h)
}

/// One axis of [`boxed`]: the near edge and the extent between an anchor and a pointer.
fn span(anchor: f64, pointer: f64) -> (f64, f64) {
    let extent = (pointer - anchor).abs().max(MIN_EXTENT);
    let near = if pointer >= anchor {
        anchor
    } else {
        anchor - extent
    };
    (near, extent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor() -> WorldPoint {
        WorldPoint::new(100.0, 100.0)
    }

    #[test]
    fn a_drag_down_right_spans_from_the_anchor() {
        let (x, y, w, h) = boxed(anchor(), WorldPoint::new(180.0, 160.0));
        assert_eq!((x, y, w, h), (100.0, 100.0, 80.0, 60.0));
    }

    #[test]
    fn a_drag_up_left_keeps_the_anchor_as_the_far_corner() {
        let (x, y, w, h) = boxed(anchor(), WorldPoint::new(40.0, 60.0));
        assert_eq!((x, y, w, h), (40.0, 60.0, 60.0, 40.0));
        assert_eq!(x + w, 100.0);
        assert_eq!(y + h, 100.0);
    }

    #[test]
    fn a_drag_past_the_anchor_stops_at_the_minimum_instead_of_flipping() {
        let (x, y, w, h) = boxed(anchor(), WorldPoint::new(99.0, 99.0));
        assert_eq!((w, h), (MIN_EXTENT, MIN_EXTENT));
        assert_eq!((x + w, y + h), (100.0, 100.0));
    }

    #[test]
    fn a_corner_reads_its_own_position_and_names_the_one_that_holds() {
        let shape = Placed {
            id: 0,
            kind: super::super::shapes::ShapeKind::Circle,
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
        };
        assert_eq!(Corner::TopLeft.at(&shape), WorldPoint::new(10.0, 20.0));
        assert_eq!(Corner::BottomRight.at(&shape), WorldPoint::new(40.0, 60.0));
        let at_bottom_right = Corner::TopLeft.opposite().at(&shape);
        assert_eq!(at_bottom_right, WorldPoint::new(40.0, 60.0));
    }
}
