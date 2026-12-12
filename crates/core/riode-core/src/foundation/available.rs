// Responsibility: The space a parent offered a box, as the value of the `@available` axis.

//! A layout that asks about *its container* needs one fact: how much room is there before this box
//! resolves its own layout. That is what a container query means, and it is the only version of the
//! question that cannot feed back into itself — the box's own resolved width is an answer, not an
//! offer, and a condition reading it would re-ask the question it is deciding.
//!
//! The value is published by the layout pass for every box that declares the axis, from the
//! constraint its parent handed it, and only when it **changes**:
//!
//! - `INFINITY` is a legitimate value: an unbounded axis is a real offer ("as much as you like"), and
//!   a comparison against it is false by arithmetic rather than by a special case.
//! - The write is not a frame of its own. A box whose offer changed is marked as interaction-dirty,
//!   so the props that gate on it re-resolve on the next frame and the frame after that settles. A
//!   breakpoint therefore lands one frame after the resize that caused it, which is the honest
//!   statement: the offer is a fact the parent's pass produces.
//! - A cycle between two boxes (A's width decides B's height decides A's width) is *possible*, and no
//!   amount of syntax prevents it. It shows up as an offer that keeps moving, which the layout's
//!   settle detection reports as an incident rather than letting a view flip forever.
//!
//! The value is physical, like every other layout fact here: `available.w` is width, whatever way the
//! box flows.

/// The room a box was offered by its parent, in logical px, before its own layout resolved.
///
/// Read as `@available.w` / `@available.h` inside a condition. It is the **content box** the box may
/// fill — its own padding is already taken out, because padding is not room its children can use and
/// a breakpoint written against the outer box would be a number nobody measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Available {
    /// The horizontal room offered. `f32::INFINITY` when the axis is unbounded.
    pub w: f32,
    /// The vertical room offered. `f32::INFINITY` when the axis is unbounded.
    pub h: f32,
}

impl Available {
    /// Nothing offered yet: what the axis reads before the first layout pass publishes a real offer.
    ///
    /// `INFINITY`, not zero — a box that has not been laid out has not been told it has no room, and
    /// `0.0` would make every `@available.w < N` condition true on the frame before the first layout.
    pub const NONE: Self = Self {
        w: f32::INFINITY,
        h: f32::INFINITY,
    };

    /// The offer a constraint states, with `padding` taken out of both axes.
    ///
    /// A bound that is not a length (an unresolved window size) stays unbounded rather than becoming
    /// a zero: `Bound` already says that, and this is where it is read.
    pub fn of(constraint: (f32, f32), padding: (f32, f32)) -> Self {
        Self {
            w: room(constraint.0 - padding.0),
            h: room(constraint.1 - padding.1),
        }
    }
}

/// A room that is a length and not negative.
fn room(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        f32::INFINITY
    }
}
