// Responsibility: Outward paint extents and the one rect growth they define.

use super::geometry::ResolvedRect;

/// How far a node's paint reaches beyond its own box, per edge, in logical px.
///
/// Passes declare their paint extent through [`Reach::outset`](super::pass::Reach::outset);
/// `LayerPaint` folds every phase into one `Outsets`, and the compiler grows the
/// node's draw box by it exactly once. Coverage decisions (layer region, draw
/// quad, clip, damage) read the grown box; shape geometry keeps reading the
/// node box, so a stroke's annulus stays centered on the boundary it strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Outsets {
    pub const ZERO: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    /// One uniform extent on every edge.
    #[inline]
    pub const fn all(extent: f32) -> Self {
        Self {
            left: extent,
            top: extent,
            right: extent,
            bottom: extent,
        }
    }

    /// Per-edge union of two claims, clamped at zero: a stage cannot shrink
    /// its node by declaring a negative extent.
    #[inline]
    pub fn max(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left).max(0.0),
            top: self.top.max(other.top).max(0.0),
            right: self.right.max(other.right).max(0.0),
            bottom: self.bottom.max(other.bottom).max(0.0),
        }
    }

    /// The largest single-edge extent.
    #[inline]
    pub fn largest(self) -> f32 {
        self.left.max(self.top).max(self.right).max(self.bottom)
    }

    /// `rect` grown by these extents.
    #[inline]
    pub fn grow(self, rect: &ResolvedRect) -> ResolvedRect {
        ResolvedRect::builder()
            .x(rect.x - self.left)
            .y(rect.y - self.top)
            .width(rect.width + self.left + self.right)
            .height(rect.height + self.top + self.bottom)
            .build()
    }
}
