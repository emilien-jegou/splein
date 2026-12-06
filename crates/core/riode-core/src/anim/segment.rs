// Single responsibility: One timeline segment — where it starts, where it lands, and how it gets there.

use std::rc::Rc;

use super::ease::Ease;
use super::transition::Transition;

/// One animated segment: a start, a landing, and the motion between them.
///
/// The three values always travel together — a timeline entry is meaningless without all of them —
/// so they are one argument instead of three, and the type can state the one thing the loose form
/// could not: a landing is either one value or one value *per item* of a staggered run.
///
/// `roadmap/signatures.md`, rule 1: past three unnamed arguments a call site cannot be read without
/// the signature open beside it.
#[derive(Clone)]
pub struct Segment {
    from: f32,
    landing: Landing,
    transition: Transition,
}

/// Where a segment lands.
#[derive(Clone)]
pub(crate) enum Landing {
    /// One value, the same for every item.
    Value(f32),
    /// One value per item of a staggered run, computed **when the timeline starts** — not when it is
    /// declared — so the closure may read state that is only true at play time.
    PerItem(Rc<dyn Fn(usize) -> f32>),
}

impl Segment {
    /// From `from` to `to`, in the house default step: a 0.2 s linear tween.
    pub const fn new(from: f32, to: f32) -> Self {
        Self {
            from,
            landing: Landing::Value(to),
            transition: Transition::ease(0.2),
        }
    }

    /// From `from`, each item landing on its own value, computed at play time.
    pub fn each(from: f32, to: impl Fn(usize) -> f32 + 'static) -> Self {
        Self {
            from,
            landing: Landing::PerItem(Rc::new(to)),
            transition: Transition::ease(0.2),
        }
    }

    /// The motion between the two ends.
    pub const fn transition(mut self, transition: Transition) -> Self {
        self.transition = transition;
        self
    }

    /// Sugar for a timed segment: `Segment::new(0.0, 1.0).ease(0.3)`.
    pub const fn ease(self, duration: f32) -> Self {
        self.transition(Transition::ease(duration))
    }

    /// Sugar for the eased segment's curve, so the chain names it rather than a `Transition` value:
    /// `Segment::new(0.0, 1.0).ease(0.3).curve(Ease::OutCubic)`.
    pub const fn curve(self, ease: Ease) -> Self {
        let transition = self.transition;
        self.transition(transition.curve(ease))
    }

    /// The value at the first frame.
    pub(crate) fn from(&self) -> f32 {
        self.from
    }

    /// The timing the entry occupies.
    pub(crate) fn timing(&self) -> Transition {
        self.transition
    }

    /// Where it lands, and whether that is known before the timeline plays.
    pub(crate) fn landing(&self) -> &Landing {
        &self.landing
    }
}
