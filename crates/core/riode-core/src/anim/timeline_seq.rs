// Single responsibility: The timeline builder — `timeline()`, `then`/`at`/`add` sequencing, and the one-step `animate` entry points.

use std::rc::Rc;

use crate::anim::ease::Ease;
use crate::reactive::Effect;
use crate::anim::timeline::{TimelineHandle, TimelineStep, StepKind};
use crate::anim::transition::{Mode, Transition};

/// Starts a timeline builder.
pub fn timeline() -> TimelineBuilder {
    TimelineBuilder {
        cursor: 0.0,
        steps: Vec::new(),
        total: 0.0,
    }
}

/// Accumulates steps; `then` chains them back to back.
pub struct TimelineBuilder {
    cursor: f32,
    steps: Vec<Rc<TimelineStep>>,
    total: f32,
}

impl TimelineBuilder {
    /// One segment, starting where the previous one ended.
    pub fn then(
        self,
        from: f32,
        to: f32,
        transition: Transition,
        write: impl Fn(f32) + 'static,
    ) -> Self {
        let cursor = self.cursor;
        self.at(cursor, from, to, transition, write)
    }

    /// One segment at an explicit timeline position.
    pub fn at(
        mut self,
        start: f32,
        from: f32,
        to: f32,
        transition: Transition,
        write: impl Fn(f32) + 'static,
    ) -> Self {
        let (duration, kind) = match transition.mode() {
            Mode::Timed(tween) => {
                (tween.duration.max(f32::EPSILON), StepKind::Timed { ease: tween.ease })
            }
            Mode::Spring(spring) => (SPRING_SLOT, StepKind::Spring { spring }),
        };
        self.cursor = start + duration;
        self.total = self.total.max(self.cursor);
        self.steps.push(Rc::new(TimelineStep {
            start,
            duration,
            from,
            to,
            kind,
            write: Rc::new(write),
        }));
        self
    }

    /// Nests another timeline, re-based at `position` — `"start"` in the
    /// doc grammar; pass the seconds you mean.
    pub fn add(mut self, nested: &TimelineHandle, position: f32) -> Self {
        for step in nested.steps_rebased(position, 1.0) {
            self.total = self.total.max(step.start + step.duration);
            self.cursor = self.cursor.max(step.start + step.duration);
            self.steps.push(step);
        }
        self
    }

    /// Registers the timeline on the ambient runtime and hands back the
    /// cursor-owning handle, playing.
    pub fn play(self) -> TimelineHandle {
        let Some(scope) = crate::reactive::hooks::current_scope() else {
            crate::reactive::hooks::no_scope()
        };
        let runtime = Rc::clone(&scope.inner.borrow().runtime);
        TimelineHandle::start(runtime, self.steps, self.total)
    }
}

/// The timeline slot a spring occupies when sequencing: springs settle on
/// physics, not a duration, so `then` reserves this much for them.
const SPRING_SLOT: f32 = 1.0;

/// `animate` — the one-step timeline. The default transition is a 0.3 s
/// out-cubic; pass a transition explicitly for anything else.
pub fn animate(from: f32, to: f32, write: impl Fn(f32) + 'static) -> TimelineHandle {
    animate_with(from, to, Transition::ease(0.3, Ease::OutCubic), write)
}

/// `animate` with an explicit transition.
pub fn animate_with(
    from: f32,
    to: f32,
    transition: Transition,
    write: impl Fn(f32) + 'static,
) -> TimelineHandle {
    timeline().then(from, to, transition, write).play()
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
    progress: impl crate::reactive::Readable<f32> + 'static,
) -> crate::reactive::Effect {
    handle.pause();
    // An effect tracks the progress read and re-seeks on every change. No
    // hook scope needed: the effect subscribes to whatever `progress` reads.
    Effect::new(handle.runtime(), move || {
        handle.seek(progress.read().clamp(0.0, 1.0));
    })
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod timeline_tests;
