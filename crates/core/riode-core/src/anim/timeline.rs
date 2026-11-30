// Responsibility: The timeline object — sequenced animated writes behind one seekable time cursor.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use crate::anim::ease::Ease;
use crate::anim::spring::Spring;
use crate::reactive::runtime::ReactiveRuntime;
use crate::reactive::signal::Signal;
use crate::reactive::ticker::Ticker;

/// One entry in a timeline: a value segment and where its writes land.
#[derive(Clone)]
pub(crate) struct TimelineStep {
    pub(crate) start: f32,
    /// Assumed length for sequencing (`then` chains) — a spring has none of
    /// its own, so it declares one (default 1 s) and is free to still be
    /// settling past it.
    pub(crate) duration: f32,
    pub(crate) from: f32,
    pub(crate) to: f32,
    pub(crate) kind: StepKind,
    pub(crate) write: Rc<dyn Fn(f32)>,
}

/// How a step produces its value at a time.
#[derive(Clone)]
pub(crate) enum StepKind {
    Timed { ease: Ease },
    Spring { spring: Spring },
}

impl TimelineStep {
    /// The value at `local` seconds into the step.
    fn value_at(&self, local: f32) -> f32 {
        match &self.kind {
            StepKind::Timed { ease } => {
                let progress = ease.sample((local / self.duration).clamp(0.0, 1.0));
                self.from + (self.to - self.from) * progress
            }
            StepKind::Spring { spring } => {
                // Springs are stateful; a seek re-integrates from the
                // segment start in fixed steps — cheap, and the cursor is
                // the only clock a timeline answers to.
                let mut track = crate::anim::track::ScalarTrack::new(*spring, self.from, self.to);
                let mut elapsed = 0.0;
                while elapsed < local {
                    let dt = (local - elapsed).min(1.0 / 60.0);
                    track.advance(dt);
                    elapsed += dt;
                }
                track.position
            }
        }
    }
}

/// The shared, cursor-owning state of a timeline.
struct TimelineState {
    steps: Vec<Rc<TimelineStep>>,
    total: f32,
    cursor: f32,
    rate: f32,
    playing: bool,
    finished: bool,
}

impl TimelineState {
    /// Writes every step's value at the cursor. Pure: no time passes.
    fn evaluate(&mut self) {
        for step in &self.steps {
            let local = (self.cursor - step.start).clamp(0.0, step.duration);
            (step.write)(step.value_at(local));
        }
    }
}

/// Advances a playing timeline once per frame.
struct TimelineTicker {
    state: Rc<RefCell<TimelineState>>,
    done: Signal<bool>,
}

impl Ticker for TimelineTicker {
    fn advance(&mut self, dt: f32) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.playing {
            return true;
        }
        state.cursor += dt * state.rate;
        let at_end = state.cursor >= state.total;
        let at_start = state.cursor <= 0.0 && state.rate < 0.0;
        state.cursor = state.cursor.clamp(0.0, state.total);
        state.evaluate();
        if at_end || at_start {
            state.playing = false;
            state.finished = true;
            drop(state);
            self.done.set(true);
            return false;
        }
        true
    }

    fn is_active(&self) -> bool {
        self.state.borrow().playing
    }
}

/// A running timeline: one cursor over a sequence of animated writes.
///
/// `animate()` returns one of these — a one-step timeline is still a
/// timeline — and so does [`timeline`]. Everything the cursor buys is
/// uniform: seek scrubs pixel-testably at any fraction, reverse plays time
/// backwards, `total_time` re-times the whole subtree, pause holds progress,
/// and nesting is a re-based evaluation of a child timeline's steps.
#[derive(Clone)]
pub struct TimelineHandle {
    state: Rc<RefCell<TimelineState>>,
    done: Signal<bool>,
    runtime: Rc<RefCell<ReactiveRuntime>>,
}

impl TimelineHandle {
    /// Scrubs to a normalized progress in `0.0..=1.0` and commits every
    /// value — the same per-frame write, once, from a different clock.
    pub fn seek(&self, fraction: f32) {
        {
            let mut state = self.state.borrow_mut();
            state.cursor = (fraction.clamp(0.0, 1.0)) * state.total;
            state.evaluate();
            if fraction >= 1.0 {
                state.playing = false;
                state.finished = true;
            }
        }
        self.wake();
    }

    /// Whether the timeline reached its end and stopped.
    pub fn is_finished(&self) -> bool {
        self.state.borrow().finished
    }

    /// The runtime the timeline ticks on — the subscription surface scrub
    /// and test harnesses build against.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.runtime)
    }

    /// The cursor as a fraction of the total.
    pub fn progress(&self) -> f32 {
        let state = self.state.borrow();
        if state.total <= 0.0 {
            0.0
        } else {
            state.cursor / state.total
        }
    }

    /// Plays time backwards (negative rate). The cursor walks home and the
    /// same evaluation writes the values.
    pub fn reverse(&self) {
        let mut state = self.state.borrow_mut();
        state.rate = -state.rate.abs();
        state.playing = true;
        state.finished = false;
        drop(state);
        self.wake();
    }

    /// Re-times the whole subtree: a rate of 2.0 runs it twice as fast.
    pub fn total_time(&self, rate: f32) {
        let mut state = self.state.borrow_mut();
        state.rate = if state.rate < 0.0 { -rate.abs() } else { rate.abs() };
    }

    /// Suspends playback, retaining progress.
    pub fn pause(&self) {
        self.state.borrow_mut().playing = false;
    }

    /// Resumes from a pause.
    pub fn resume(&self) {
        let mut state = self.state.borrow_mut();
        state.playing = true;
        state.finished = false;
        drop(state);
        self.wake();
    }

    /// Resolves to when the timeline reaches its end (or its start under
    /// reverse) and stops.
    pub fn finished(&self) -> impl Future<Output = ()> + 'static {
        FinishedFuture {
            handle: self.clone(),
            armed: false,
        }
    }

    fn wake(&self) {
        self.runtime.borrow_mut().wake();
    }

    /// Appends this timeline's steps onto another builder, re-based at
    /// `offset` — nesting is a tree walk over the same evaluation.
    pub(crate) fn steps_rebased(&self, offset: f32, rate: f32) -> Vec<Rc<TimelineStep>> {
        let state = self.state.borrow();
        state
            .steps
            .iter()
            .map(|step| {
                let mut rebased = (**step).clone();
                rebased.start = offset + step.start * rate;
                rebased.duration *= rate;
                Rc::new(rebased)
            })
            .collect()
    }
}

struct FinishedFuture {
    handle: TimelineHandle,
    armed: bool,
}

impl Future for FinishedFuture {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.handle.state.borrow().finished {
            return Poll::Ready(());
        }
        if !self.armed {
            self.armed = true;
            let waker = cx.waker().clone();
            // The done signal fires exactly when the timeline stops; the
            // watch wakes this future then. No polling loop.
            self.handle.done.watch(move |_| waker.wake_by_ref());
        }
        Poll::Pending
    }
}

impl TimelineHandle {
    pub(crate) fn start(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        steps: Vec<Rc<TimelineStep>>,
        total: f32,
    ) -> Self {
        let done = Signal::new(Rc::clone(&runtime), false);
        let state = Rc::new(RefCell::new(TimelineState {
            steps,
            total,
            cursor: 0.0,
            rate: 1.0,
            playing: true,
            finished: total <= 0.0,
        }));
        runtime.borrow_mut().register_ticker(Box::new(TimelineTicker {
            state: Rc::clone(&state),
            done,
        }));
        Self {
            state,
            done,
            runtime,
        }
    }
}

