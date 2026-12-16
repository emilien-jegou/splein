// Responsibility: f64 world coordinates — the points and rects a camera projects from.

//! The coordinate space a plane moves through.
//!
//! Layout in this tree is `f32` and stays that way: a node's `x`/`y` are insets against its parent's
//! frame, so a box's absolute position is accumulated through the transform chain and never stored
//! (`dsl/placement.rs`). That is what makes an *unbounded* world affordable — the only coordinate
//! that grows without limit is the camera's, and [`Camera`](crate::foundation::Camera) holds it here
//! in `f64`.
//!
//! So these types exist for exactly one reason: a world position can be a hundred million units from
//! the origin, where `f32` spacing is eight units, and a document that cannot express adjacent
//! positions cannot be panned to. Everything that is *not* a world coordinate stays `f32`
//! ([`Point`](crate::foundation::Point), [`ResolvedRect`](crate::foundation::ResolvedRect)).
//!
//! Nothing here knows about a camera, a viewport or a zoom. Projection is
//! [`Camera`](crate::foundation::Camera)'s job; a conversion to `f32` without one would be a cast with
//! no meaning, because the only way a world rect becomes a pixel rect is through a rebase.

use super::geometry::{Point, ResolvedRect};

/// A point in world coordinates, at the precision an unbounded plane needs.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct WorldPoint {
    /// Distance from the world origin, horizontally, in world units.
    pub x: f64,
    /// Distance from the world origin, vertically, in world units.
    pub y: f64,
}

impl WorldPoint {
    /// The world origin.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    /// A point from two world coordinates.
    #[must_use]
    #[inline(always)]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

impl From<Point> for WorldPoint {
    /// Widens a layout point into the world space. Lossless, which is why it is the only automatic
    /// conversion between the two: narrowing is the camera's, because it needs an origin to narrow
    /// *against*.
    #[inline(always)]
    fn from(point: Point) -> Self {
        Self {
            x: f64::from(point.x),
            y: f64::from(point.y),
        }
    }
}

/// A rectangle in world coordinates.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct WorldRect {
    /// Left edge, in world units.
    pub x: f64,
    /// Top edge, in world units.
    pub y: f64,
    /// Extent along the horizontal axis.
    pub width: f64,
    /// Extent along the vertical axis.
    pub height: f64,
}

impl WorldRect {
    /// An empty rectangle at the origin.
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    /// A rect from its corner and extent, with a negative extent clamped to zero.
    ///
    /// Four positional arguments rather than a builder: a rect is written far more often than it is
    /// configured, and a corner plus an extent admits no optional field.
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    /// The right edge.
    #[must_use]
    #[inline(always)]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    /// The bottom edge.
    #[must_use]
    #[inline(always)]
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// The centre.
    #[must_use]
    #[inline(always)]
    pub fn center(&self) -> WorldPoint {
        WorldPoint::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    /// The area, in world units squared.
    #[must_use]
    #[inline(always)]
    pub fn area(&self) -> f64 {
        self.width * self.height
    }

    /// Whether this rect holds no area.
    #[must_use]
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Whether every coordinate is finite — what a camera refuses to be built from.
    #[must_use]
    #[inline(always)]
    pub fn is_finite(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }

    /// Whether `point` lies inside, edges included.
    #[must_use]
    #[inline(always)]
    pub fn contains(&self, point: WorldPoint) -> bool {
        point.x >= self.x && point.x <= self.right() && point.y >= self.y && point.y <= self.bottom()
    }

    /// Whether any part of this rect meets `other`, a collapsed rect counting as the point at its
    /// origin — the same rule [`ResolvedRect`] uses, so a window test and a paint test agree.
    #[must_use]
    #[inline(always)]
    pub fn intersects(&self, other: &Self) -> bool {
        self.x <= other.right()
            && other.x <= self.right()
            && self.y <= other.bottom()
            && other.y <= self.bottom()
    }

    /// The smallest rect holding both — the union a content extent is built from.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            width: self.right().max(other.right()) - x,
            height: self.bottom().max(other.bottom()) - y,
        }
    }

    /// This rect grown by `by` on every side. A negative value shrinks it.
    #[must_use]
    pub fn outset(&self, by: f64) -> Self {
        Self {
            x: self.x - by,
            y: self.y - by,
            width: self.width + by * 2.0,
            height: self.height + by * 2.0,
        }
    }

    /// This rect moved by `by`.
    #[must_use]
    pub fn translate(&self, by: WorldPoint) -> Self {
        Self {
            x: self.x + by.x,
            y: self.y + by.y,
            ..*self
        }
    }

    /// The area shared with `other`, empty when they do not meet.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self {
            x,
            y,
            width: self.right().min(other.right()) - x,
            height: self.bottom().min(other.bottom()) - y,
        }
    }
}

impl From<ResolvedRect> for WorldRect {
    /// Widens a pixel rect into the world space without a camera, which is only meaningful for a
    /// viewport-shaped quantity — a plane's box, not content. Content comes from `f64`.
    #[inline(always)]
    fn from(rect: ResolvedRect) -> Self {
        Self {
            x: f64::from(rect.x),
            y: f64::from(rect.y),
            width: f64::from(rect.width),
            height: f64::from(rect.height),
        }
    }
}
