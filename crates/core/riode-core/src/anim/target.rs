// Responsibility: The writable target a target-first timeline segment addresses — the value it
// writes, and the value it starts from.

use std::rc::Rc;

use super::imports::*;
use super::segment::Segment;
use super::timeline_seq::TimelineBuilder;
use super::transition::Transition;

/// A value a timeline can write *and* read: the `from` of a target-first segment is read from here
/// when the timeline plays, and the same handle is where the segment's landing goes.
///
/// Two implementations, both values a caller already holds: a plain [`Signal<f32>`], whose write is
/// the obvious one, and [`Animated`], whose write retargets the follower it already owns — the
/// difference between "jump there" and "glide there" stays the difference between the two types, and
/// this trait never decides it.
pub trait AnimTarget: Clone + 'static {
    /// The value as it is right now.
    fn value(&self) -> f32;
    /// Applies the segment's landing.
    fn write(&self, value: f32);
}

impl AnimTarget for Signal<f32> {
    fn value(&self) -> f32 {
        (*self)()
    }

    fn write(&self, value: f32) {
        self.set(value);
    }
}

impl AnimTarget for Animated {
    fn value(&self) -> f32 {
        self()
    }

    fn write(&self, value: f32) {
        self.set(value);
    }
}

impl TimelineBuilder {
    /// One segment onto `target`, starting from wherever the target is **when the timeline plays**.
    ///
    /// This is [`then`](Self::then) with the two arguments an author never chose: the write closure
    /// (`target.write`) and `from` (`target.value()`, read at play time rather than at declaration,
    /// so a segment declared in a component body follows the value the last frame left behind).
    /// `to` is the landing, and the transition is the motion — the two things the call site actually
    /// decides.
    ///
    /// ```ignore
    /// let lift = use_signal(0.0);
    /// timeline().to(&lift, 12.0, Transition::snappy()).play();
    /// ```
    pub fn to(mut self, target: &impl AnimTarget, to: f32, transition: Transition) -> Self {
        let segment = Segment::new(0.0, to).transition(transition);
        let start = self.cursor;
        let landing = target.clone();
        let entry = self.push(start, &segment, Rc::new(move |v| landing.write(v)));
        let origin = target.clone();
        self.deferred_from
            .push((entry, Rc::new(move || origin.value())));
        self
    }
}
