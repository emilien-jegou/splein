// Single responsibility: The timeline builder — `timeline()`, `then`/`at`/`add` sequencing, and the one-step `animate` entry points.

use std::rc::Rc;

use bon::bon;

use super::imports::*;
use super::position::Position;
use super::segment::{Landing, Segment};
use super::stagger::Stagger;
use super::timeline::{TimelineHandle, TimelineStep, StepKind};
use super::ease::Ease;
use super::transition::Mode;

/// Starts a timeline builder.
pub fn timeline() -> TimelineBuilder {
    TimelineBuilder {
        cursor: 0.0,
        steps: Vec::new(),
        total: 0.0,
        last: None,
        labels: Vec::new(),
        deferred: Vec::new(),
        deferred_from: Vec::new(),
    }
}

/// Accumulates steps; `then` chains them back to back.
pub struct TimelineBuilder {
    pub(super) cursor: f32,
    pub(super) steps: Vec<Rc<TimelineStep>>,
    pub(super) total: f32,
    /// The entry just inserted, as `(start, duration)` — what `<` and `>` are
    /// relative to. Distinct from `cursor`, which an out-of-order `at` can move
    /// behind the last entry.
    pub(super) last: Option<(f32, f32)>,
    /// Named times, recorded where the next entry would start.
    pub(super) labels: Vec<(String, f32)>,
    /// Targets a per-item closure will compute, as `(step index, compute)`.
    /// Resolved in [`TimelineBuilder::play`], which is what "computed when the
    /// animation starts" means — the builder call is declaration time.
    deferred: Vec<(usize, Rc<dyn Fn() -> f32>)>,
    /// The `from` half of the same idea: a target-first segment starts from the value its target
    /// holds when the timeline plays, resolved in [`play`](Self::play) for the same reason.
    pub(super) deferred_from: Vec<(usize, Rc<dyn Fn() -> f32>)>,
}

#[bon]
impl TimelineBuilder {
    /// One segment, starting where the previous one ended.
    pub fn then(self, segment: Segment, write: impl Fn(f32) + 'static) -> Self {
        let cursor = self.cursor;
        self.at().position(cursor).segment(segment).write(write).call()
    }

    /// One segment at an explicit timeline position.
    ///
    /// The position is either seconds or the grammar [`Position`] parses:
    /// `"<"` for where the previous entry started, `">"` for where it ended,
    /// `"+="`/`"-="` for an offset from that end, and `"label"`/`"label+=0.2"`
    /// for a time named by [`label`](Self::label). Resolved here, at insertion:
    /// the engine only ever sees seconds.
    #[builder]
    pub fn at(
        mut self,
        position: impl Into<Position>,
        segment: Segment,
        write: impl Fn(f32) + 'static,
    ) -> Self {
        let start = position.into().resolve(self.last, &self.labels);
        let entry = self.push(start, &segment, Rc::new(write));
        // One entry is item 0 of a run, which is what a per-item landing means here.
        self.defer(entry, &segment, 0);
        self
    }

    /// Pushes one entry and returns its index, so a deferred landing can find it again.
    ///
    /// A per-item landing is written as `0.0` here and replaced by [`play`](Self::play), which is
    /// what "computed when the animation starts" means: the builder call is declaration time.
    pub(super) fn push(&mut self, start: f32, segment: &Segment, write: Rc<dyn Fn(f32)>) -> usize {
        let (duration, kind) = match segment.timing().mode() {
            Mode::Timed(tween) => {
                (tween.duration.max(f32::EPSILON), StepKind::Timed { ease: tween.ease })
            }
            Mode::Spring(spring) => (SPRING_SLOT, StepKind::Spring { spring }),
        };
        let to = match segment.landing() {
            Landing::Value(to) => *to,
            Landing::PerItem(_) => 0.0,
        };
        self.last = Some((start, duration));
        self.cursor = start + duration;
        self.total = self.total.max(self.cursor);
        self.steps.push(Rc::new(TimelineStep {
            start,
            duration,
            from: segment.from(),
            to,
            kind,
            write,
            spring_cache: std::cell::RefCell::new(None),
        }));
        self.steps.len() - 1
    }

    /// Records a per-item landing to be resolved at play time; a value landing needs nothing.
    fn defer(&mut self, entry: usize, segment: &Segment, index: usize) {
        if let Landing::PerItem(landing) = segment.landing() {
            let landing = Rc::clone(landing);
            self.deferred.push((entry, Rc::new(move || landing(index))));
        }
    }

    /// Names the time the next entry would start at.
    ///
    /// A label is one entry in a list the builder keeps; nothing outlives it,
    /// and a position naming it resolves to seconds at insertion.
    pub fn label(mut self, name: impl Into<String>) -> Self {
        let at = self.cursor;
        self.labels.push((name.into(), at));
        self
    }

    /// Adds one entry per item of a run, spaced by `stagger`.
    ///
    /// The timeline form of the motion spec's stagger (§1.6): every entry shares a segment and
    /// differs only by its delay, and `write` receives the item's index so a view can address the
    /// row it is animating. The run is placed from the current cursor, and the cursor ends up after
    /// the latest entry — not after the last index, which is a different entry when the run counts
    /// backwards.
    ///
    /// A `Segment::each` landing is resolved here one index at a time, at play time, so a wall of
    /// cells can land on a value its own row computes. The two used to be separate calls; they were
    /// one declaration with a different landing.
    #[builder]
    pub fn stagger(
        mut self,
        stagger: Stagger,
        segment: Segment,
        write: impl Fn(usize, f32) + 'static,
    ) -> Self {
        let base = self.cursor;
        let first = self.steps.len();
        let shared = Rc::new(write);
        for index in 0..stagger.count() {
            let start = base + stagger.offset(index);
            let shared = Rc::clone(&shared);
            let write: Rc<dyn Fn(f32)> = Rc::new(move |value| shared(index, value));
            let entry = self.push(start, &segment, write);
            self.defer(entry, &segment, index);
        }
        self.seal_run(first)
    }

    /// Closes a run: its end is its latest entry, which is the last index only
    /// when the run counts forwards. `>` after a backwards run must name the
    /// latest entry too, so both the cursor and `last` follow it, and the
    /// timeline is measured against the whole run.
    fn seal_run(mut self, first: usize) -> Self {
        let latest = self.steps[first..]
            .iter()
            .max_by(|a, b| (a.start + a.duration).total_cmp(&(b.start + b.duration)))
            .map(|step| (step.start, step.duration));
        if let Some((start, duration)) = latest {
            self.last = Some((start, duration));
            self.cursor = start + duration;
        }
        self.total = self.total.max(self.cursor);
        self
    }

    /// Nests another timeline, re-based at `position` — `"start"` in the
    /// doc grammar; pass the seconds you mean, or a [`Position`] literal.
    pub fn add(mut self, nested: &TimelineHandle, position: impl Into<Position>) -> Self {
        let position = position.into().resolve(self.last, &self.labels);
        let nested_steps = nested.steps_rebased(position, nested.rate());
        for step in &nested_steps {
            self.total = self.total.max(step.start + step.duration);
            self.cursor = self.cursor.max(step.start + step.duration);
            self.steps.push(Rc::clone(step));
        }
        if let Some(latest) = nested_steps.iter().max_by(|a, b| {
            (a.start + a.duration).total_cmp(&(b.start + b.duration))
        }) {
            self.last = Some((latest.start, latest.duration));
        }
        self
    }

    /// Registers the timeline on the ambient runtime and hands back the
    /// cursor-owning handle, playing.
    pub fn play(mut self) -> TimelineHandle {
        let Some(scope) = current_scope() else {
            crate::reactive::hooks::no_scope()
        };
        // A deferred target is resolved here, once, before the state owns the
        // steps: the step is rebuilt rather than mutated in place, because the
        // `Rc` may already have been shared by a `>`/`add` re-base.
        for (index, compute) in std::mem::take(&mut self.deferred) {
            if let Some(slot) = self.steps.get_mut(index) {
                let mut step = (**slot).clone();
                step.to = compute();
                *slot = Rc::new(step);
            }
        }
        for (index, compute) in std::mem::take(&mut self.deferred_from) {
            if let Some(slot) = self.steps.get_mut(index) {
                let mut step = (**slot).clone();
                step.from = compute();
                *slot = Rc::new(step);
            }
        }
        let runtime = Rc::clone(&scope.inner.borrow().runtime);
        TimelineHandle::start(runtime, self.steps, self.total, self.labels)
    }
}

/// The timeline slot a spring occupies when sequencing: springs settle on
/// physics, not a duration, so `then` reserves this much for them.
const SPRING_SLOT: f32 = 1.0;

/// `animate` — the one-step timeline. The default transition is a 0.3 s
/// out-cubic; pass a transition explicitly for anything else.
pub fn animate(from: f32, to: f32, write: impl Fn(f32) + 'static) -> TimelineHandle {
    animate_with(Segment::new(from, to).ease(0.3).curve(Ease::OutCubic), write)
}

/// `animate` with an explicit segment.
pub fn animate_with(segment: Segment, write: impl Fn(f32) + 'static) -> TimelineHandle {
    timeline().then(segment, write).play()
}

/// Scrub — binds a timeline's progress to a scroll fraction, clamped.
///
/// A driver on the timeline, not a new system: every write of `progress`
/// seeks the handle to that fraction. Pauses the timeline's own playhead —
/// the scroll owns the cursor now. `Scrub::smooth` (a retargeting spring on
/// progress) is parked with the spring work; today the binding is direct,
/// which is already the GSAP `scrub: true` shape. Returns the subscription —
/// an `Effect` disposes when dropped, so the caller must hold it for the
/// binding's lifetime (a component-body `scrub` call does: the body's return
/// keeps it only for the build; hold it in a remembered slot to outlive one).
pub fn scrub(
    handle: TimelineHandle,
    progress: impl Readable<f32> + 'static,
) -> Effect {
    super::scrub::scrub_with(handle, progress, super::scrub::Scrub::Direct)
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod timeline_tests;

#[cfg(test)]
#[path = "timeline_repeat_tests.rs"]
mod timeline_repeat_tests;

#[cfg(test)]
#[path = "position_tests.rs"]
mod position_tests;

#[cfg(test)]
#[path = "stagger_tests.rs"]
mod stagger_tests;
