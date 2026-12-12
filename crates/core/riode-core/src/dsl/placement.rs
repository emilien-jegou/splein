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
use crate::foundation::{Anchor, Position};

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
    /// The region the box is kept inside — `within={Boundary::WINDOW}`, or another box's rect.
    ///
    /// A *region*, not an action: the box is placed as its coordinates say and then moved back inside
    /// if it hangs out, because keeping a box inside something needs its own measured size, which no
    /// coordinate states. `None` leaves it wherever the placement put it.
    pub within: Option<Boundary>,
}
