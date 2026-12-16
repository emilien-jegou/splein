// Responsibility: Where a box sits — one record, because its four facts answer one question.

//! `position`, `anchor`, the six inset coordinates and `reserve` are not four properties. They are
//! four answers to "where is this box", and the answers constrain each other: an anchor is a
//! placement, so it implies leaving the flow; a reserved box is measured with the flow *while* being
//! placed outside it; and an inset only reaches anything if the box is out of the flow at all (the
//! compiler says so, in `engine/placement.rs`).
//!
//! One field on the box is what keeps that coupling in one place. A new placement prop — a clamp, a
//! layer, an offset scheme — is a field here, and every caller that already says "this is where the
//! box sits" says it without changing.

use super::boundary::Boundary;
use super::place::Insets;
use crate::foundation::{Anchor, Position, WorldPoint};

/// Where a box sits: in its parent's flow or out of it, which frame it pins to, and the coordinates
/// it states.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    /// Whether the box takes part in its parent's flow.
    pub position: Position,
    /// The parent-frame edge pair the box pins itself to, when it names one.
    ///
    /// Stated as a placement rather than as a position: `anchor="center"` *is* the answer to where
    /// the box goes, and a box anchored to nothing would have half a sentence.
    pub anchor: Option<Anchor>,
    /// The coordinates the box states, unresolved — see [`Insets`] for what each one means.
    pub insets: Insets,
    /// Measured with the flow while placed by its anchor (`position="absolute reserve"`).
    pub reserve: bool,
    /// The `f64` placement a `<node>` states, when it states one.
    ///
    /// Outranks [`Placement::insets`] on both axes, because it is the more specific statement: a box
    /// that says `x=` in world units and `left=` in readings has contradicted itself, and the wide
    /// one is the answer the canvas needs. A `<node>` is placed with it and nothing else.
    pub world: Option<WorldPlacement>,
    /// The region the box is kept inside — `within={Boundary::WINDOW}`, or another box's rect.
    ///
    /// A *region*, not an action: the box is placed as its coordinates say and then moved back inside
    /// if it hangs out, because keeping a box inside something needs its own measured size, which no
    /// coordinate states. `None` leaves it wherever the placement put it.
    pub within: Option<Boundary>,
}

/// A `<node>`'s placement, in `f64` — the one spelling that can carry a world coordinate.
///
/// `left`/`top` are `Coord`s, whose value is an `f32` reading and often a *pointer* at another box;
/// a world coordinate cannot ride either. This is the same answer in the widest unit the tree has,
/// so a node at world 10⁸ is stated exactly and rebased once, at the plane's edge, instead of being
/// rounded on the way in.
///
/// Not in [`Insets`] for that reason: an inset is `f32` *and* a reading, and this is neither. It is
/// still placement, which is why it lives beside the insets rather than on the box's geometry.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct WorldPlacement {
    /// The world point this box's top-left corner sits at.
    pub at: WorldPoint,
}

impl WorldPlacement {
    /// A placement at `at`.
    #[must_use]
    pub const fn of(at: WorldPoint) -> Self {
        Self { at }
    }

    /// The same placement with one axis restated, so `x=` alone leaves `y` where it was.
    #[must_use]
    pub const fn with_x(self, x: f64) -> Self {
        Self {
            at: WorldPoint::new(x, self.at.y),
        }
    }

    /// The `y` twin of [`WorldPlacement::with_x`].
    #[must_use]
    pub const fn with_y(self, y: f64) -> Self {
        Self {
            at: WorldPoint::new(self.at.x, y),
        }
    }
}
