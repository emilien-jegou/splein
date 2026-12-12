// Responsibility: The geometry a bound handle publishes — six coordinates, two extents, nine points.

//! The read side of a reference, and the only place a caller asks "where is that box".
//!
//! Split from `element_ref.rs` because it is a different job: the handle is identity, binding and
//! events; this is measurement. Every method answers from the same `GeometrySnapshot`, in **window
//! coordinates**, so a placement built out of these numbers needs no conversion of its own.
//!
//! Two kinds of answer, and the difference is the point:
//!
//! - **`Coord`/`Extent`** — a *deferred* reading, which is what a placement prop takes. It carries
//!   this handle, so the layout pass can order the two boxes in one pass and report a cycle. The
//!   prop name decides which of the box's edges moves, which is why there is no `origin` anywhere.
//! - **`Option<Point>`** — a plain read for Rust code that wants a point now. Nothing places
//!   against it, so it does not need to carry a handle.
//!
//! Nothing here is reactive: a read does not dirty a node, so reading geometry cannot schedule a
//! frame. The trade is stated on [`ElementRef`](super::ElementRef) — a caller that wants to react
//! must sample.

use super::super::place::{Coord, Edge, Extent};
use super::ElementRef;
use crate::foundation::Point;

impl ElementRef {
    /// This box's leading edge, horizontally.
    pub fn left(&self) -> Coord {
        Coord::of(self.clone(), Edge::Left)
    }

    /// This box's trailing edge, horizontally.
    pub fn right(&self) -> Coord {
        Coord::of(self.clone(), Edge::Right)
    }

    /// This box's leading edge, vertically.
    pub fn top(&self) -> Coord {
        Coord::of(self.clone(), Edge::Top)
    }

    /// This box's trailing edge, vertically.
    pub fn bottom(&self) -> Coord {
        Coord::of(self.clone(), Edge::Bottom)
    }

    /// The middle of this box, horizontally — a coordinate, not a point.
    pub fn center_x(&self) -> Coord {
        Coord::of(self.clone(), Edge::CenterX)
    }

    /// The middle of this box, vertically.
    pub fn center_y(&self) -> Coord {
        Coord::of(self.clone(), Edge::CenterY)
    }

    /// How wide this box was measured.
    pub fn width(&self) -> Extent {
        Extent::of(self.clone(), Edge::Width)
    }

    /// How tall this box was measured.
    pub fn height(&self) -> Extent {
        Extent::of(self.clone(), Edge::Height)
    }

    /// The top-left corner — where the box starts.
    pub fn top_left(&self) -> Option<Point> {
        self.point(0.0, 0.0)
    }

    /// The middle of the top edge.
    pub fn top_center(&self) -> Option<Point> {
        self.point(0.5, 0.0)
    }

    /// The top-right corner.
    pub fn top_right(&self) -> Option<Point> {
        self.point(1.0, 0.0)
    }

    /// The middle of the left edge.
    pub fn center_left(&self) -> Option<Point> {
        self.point(0.0, 0.5)
    }

    /// The centre of the box.
    pub fn center(&self) -> Option<Point> {
        self.point(0.5, 0.5)
    }

    /// The middle of the right edge.
    pub fn center_right(&self) -> Option<Point> {
        self.point(1.0, 0.5)
    }

    /// The bottom-left corner.
    pub fn bottom_left(&self) -> Option<Point> {
        self.point(0.0, 1.0)
    }

    /// The middle of the bottom edge.
    pub fn bottom_center(&self) -> Option<Point> {
        self.point(0.5, 1.0)
    }

    /// The bottom-right corner.
    pub fn bottom_right(&self) -> Option<Point> {
        self.point(1.0, 1.0)
    }

    /// A point inside the box, as a fraction of its width and height.
    ///
    /// One function for the nine named points rather than nine copies of the same arithmetic: a
    /// corner and an edge midpoint differ only in which fraction they take.
    fn point(&self, across: f32, down: f32) -> Option<Point> {
        self.rect().map(|rect| {
            Point::new(
                rect.x + rect.width * across,
                rect.y + rect.height * down,
            )
        })
    }
}
