// Responsibility: The six coordinates a box states, held unresolved, and the point where they are asked for.

//! Held by the box rather than resolved on the spot, because a reading keeps the handle it came from:
//! who it points at is a fact the layout pass needs, and a resolved `f32` would have thrown it away.
//! [`Insets::anchors_in`] is the point where the numbers are finally asked for.

use super::super::super::foundation::{Anchors, Point};
use super::{Coord, Reads};
use crate::tree::NodeId;

/// The six coordinates a positioned box may state.
///
/// Held by the box rather than resolved on the spot, because a reading keeps the handle it came
/// from: who it points at is a fact the layout pass needs, and a resolved `f32` would have thrown it
/// away. `anchors_in` is the point where the numbers are finally asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Insets {
    /// The box's leading edge, horizontally.
    pub left: Option<Coord>,
    /// The box's trailing edge, horizontally.
    pub right: Option<Coord>,
    /// The box's leading edge, vertically.
    pub top: Option<Coord>,
    /// The box's trailing edge, vertically.
    pub bottom: Option<Coord>,
    /// The box's own middle, horizontally.
    pub center_x: Option<Coord>,
    /// The box's own middle, vertically.
    pub center_y: Option<Coord>,
}

impl Insets {
    /// The boxes these coordinates read, in axis order.
    ///
    /// A stated number names nothing, so a box that states all six follows nobody and costs the
    /// ordering pass an empty iterator.
    pub(crate) fn sources(&self) -> impl Iterator<Item = NodeId> + '_ {
        [
            &self.left,
            &self.right,
            &self.top,
            &self.bottom,
            &self.center_x,
            &self.center_y,
        ]
        .into_iter()
        .filter_map(|coordinate| coordinate.as_ref().and_then(|coordinate| coordinate.source()))
    }

    /// The numbers these coordinates are worth, in the space whose origin is `origin`.
    ///
    /// Called by the layout pass with the positioned box's parent origin and a reader over the tree
    /// it is placing, which is what turns a reading taken in window coordinates into the parent-local
    /// inset the placement expects. A coordinate that cannot be read yet answers `None` and drops out
    /// of the axis, so the box falls back to its `anchor` on that axis rather than being placed at a
    /// zero nobody wrote.
    pub(crate) fn anchors_in(&self, origin: Point, read: Reads<'_>) -> Anchors {
        Anchors {
            left: self.left.as_ref().and_then(|c| c.value_in(origin, read)),
            right: self.right.as_ref().and_then(|c| c.value_in(origin, read)),
            top: self.top.as_ref().and_then(|c| c.value_in(origin, read)),
            bottom: self.bottom.as_ref().and_then(|c| c.value_in(origin, read)),
            center_x: self.center_x.as_ref().and_then(|c| c.value_in(origin, read)),
            center_y: self.center_y.as_ref().and_then(|c| c.value_in(origin, read)),
        }
    }
}

