// Responsibility: Multi-point keyframes on one timeline property — consecutive
// segments on the same write, each with its own easing.

use std::rc::Rc;

use super::ease::Ease;
use super::position::Position;
use super::timeline::{StepKind, TimelineStep};
use super::timeline_seq::TimelineBuilder;

#[bon::bon]
impl TimelineBuilder {
    /// Lays `points` — `(at, value, ease-into-it)` triples, `at` a fraction of
    /// `span` — as consecutive steps on one write, starting at `position`.
    ///
    /// The whole thing is the A4 keyframes shape: a property that passes
    /// through several values on the way to its end, each leg eased on its
    /// own. The first point anchors the start value (its `at` should be 0.0);
    /// the last one is where the property lands. Segments with zero length
    /// are refused by name — an instant jump inside a keyframe list is what
    /// two separate entries are for.
    #[builder]
    pub fn keyframes(
        mut self,
        position: impl Into<Position>,
        span: f32,
        write: impl Fn(f32) + 'static,
        points: &[(f32, f32, Ease)],
    ) -> Self {
        assert!(
            span > 0.0,
            "keyframes: a span of {span} carries no time; give the property room"
        );
        assert!(
            points.len() >= 2,
            "keyframes: at least an anchor and a landing point"
        );
        let start = position.into().resolve(self.last, &self.labels);
        let span = span.max(f32::EPSILON);
        let write = Rc::new(write);
        let mut at = points[0].0;
        assert!(
            (0.0..=1.0).contains(&at),
            "keyframes: the first point anchors at fraction {at}; start at 0.0"
        );
        for (index, &(fraction, value, ease)) in points.iter().enumerate().skip(1) {
            assert!(
                fraction > at,
                "keyframes: point {index} sits at {fraction}, at or before the previous point at {at} — a zero-length leg is a jump, and jumps are two entries"
            );
            let leg = (fraction - at) * span;
            let from = points[index - 1].1;
            let offset = at * span;
            // A keyframe leg's duration IS its time slice; springs don't fit
            // a fractional layout, so legs are eased tweens only.
            let kind = StepKind::Timed { ease };
            self.steps.push(Rc::new(TimelineStep {
                start: start + offset,
                duration: leg,
                from,
                to: value,
                kind,
                write: Rc::clone(&write) as Rc<dyn Fn(f32)>,
                spring_cache: std::cell::RefCell::new(None),
            }));
            self.total = self.total.max(start + offset + leg);
            at = fraction;
        }
        self.cursor = start + at * span;
        self.last = Some((start, at * span));
        self
    }
}
