// Responsibility: The timeline object — sequenced animated writes behind one seekable time cursor.

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use super::imports::*;
use super::ease::Ease;
use super::snap::SnapState;
use super::spring::Spring;
use super::timeline_state::{FinishedFuture, TimelineState, TimelineTicker};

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
    pub(crate) spring_cache: RefCell<Option<(f32, crate::anim::track::ScalarTrack)>>,
}

/// How a step produces its value at a time.
#[derive(Clone)]
pub(crate) enum StepKind {
    Timed { ease: Ease },
    Spring { spring: Spring },
}

/// One evaluation pass: each writer plus the value it should receive now.
pub(super) type TimelineWrites = Vec<(Rc<dyn Fn(f32)>, f32)>;

impl TimelineStep {
    /// The value and settle state at `local` seconds into the step.
    pub(super) fn sample_at(&self, local: f32) -> (f32, bool) {
        match &self.kind {
            StepKind::Timed { ease } => {
                let progress = ease.sample((local / self.duration).clamp(0.0, 1.0));
                (self.from + (self.to - self.from) * progress, true)
            }
            StepKind::Spring { spring } => {
                let mut cache = self.spring_cache.borrow_mut();
                let (mut elapsed, mut track) = match cache.take() {
                    Some((elapsed, track)) if elapsed <= local => (elapsed, track),
                    _ => (
                        0.0,
                        crate::anim::track::ScalarTrack::new(*spring, self.from, self.to),
                    ),
                };
                // Continue incrementally during forward playback. Seeking
                // backwards resets and deterministically replays the spring.
                while elapsed < local && !track.is_settled() {
                    let dt = (local - elapsed).min(1.0 / 60.0);
                    track.advance(dt);
                    elapsed += dt;
                }
                let sample = (track.position, track.is_settled());
                *cache = Some((elapsed, track));
                sample
            }
        }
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
    pub(super) state: Rc<RefCell<TimelineState>>,
    pub(super) done: Signal<bool>,
    pub(super) runtime: Rc<RefCell<ReactiveRuntime>>,
    /// The declared labels and the landing in flight — see [`super::snap`].
    pub(super) snap: Rc<SnapState>,
}

impl TimelineHandle {
    /// Scrubs to a normalized progress in `0.0..=1.0` and commits every
    /// value — the same per-frame write, once, from a different clock.
    pub fn seek(&self, fraction: f32) {
        if !fraction.is_finite() {
            return;
        }
        let finished = fraction >= 1.0;
        let writes = {
            let mut state = self.state.borrow_mut();
            state.cursor = (fraction.clamp(0.0, 1.0)) * state.total;
            let (_, writes) = state.evaluate();
            if finished {
                state.playing = false;
            }
            state.finished = finished;
            writes
        };
        for (write, value) in writes {
            write(value);
        }
        if finished {
            self.done.set(true);
        } else {
            self.done.set(false);
        }
        self.wake();
    }

    /// Whether the timeline reached its end and stopped.
    pub fn is_finished(&self) -> bool {
        self.state.borrow().finished
    }

    /// Replays the whole timeline `times` more times after this pass ends
    /// (A4's repeat-on-timeline, the GSAP `repeat: n` shape). A manual
    /// `seek` is terminal and never spends a repeat; a skipped timeline
    /// (reduced motion) finishes instantly regardless.
    pub fn repeat(self, times: u32) -> Self {
        self.state.borrow_mut().remaining_repeats = times;
        self
    }

    /// Loops the timeline until `pause` stops it.
    pub fn repeat_forever(self) -> Self {
        self.repeat(u32::MAX)
    }

    /// Rests on the last frame for `secs` between two passes of a repeat.
    ///
    /// The gap a pulsing indicator needs — "five times, 200 ms apart" — is one count and one hold,
    /// not a hand-rolled effect: the hold belongs to the repeat, so it is spent between passes and
    /// never inside one. It is applied to every repeat this handle owes, including
    /// [`repeat_forever`](Self::repeat_forever)'s, and does nothing without a repeat to space.
    pub fn repeat_delay(self, secs: f32) -> Self {
        if secs.is_finite() && secs > 0.0 {
            let mut state = self.state.borrow_mut();
            state.repeat_delay = secs;
            state.repeat_wait = secs;
        }
        self
    }

    /// The runtime the timeline ticks on — the subscription surface scrub
    /// and test harnesses build against.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.runtime)
    }

    /// The cursor as a fraction of the total, clamped to it: a finished
    /// timeline reads 1.0 exactly, not the accumulation error the float walk
    /// leaves on the cursor.
    pub fn progress(&self) -> f32 {
        let state = self.state.borrow();
        if state.total <= 0.0 {
            0.0
        } else {
            state.cursor.min(state.total) / state.total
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
        if !rate.is_finite() {
            return;
        }
        let mut state = self.state.borrow_mut();
        state.rate = rate;
        state.playing = rate != 0.0;
        state.finished = false;
        drop(state);
        self.wake();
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
        let should_register = {
            let mut state = self.state.borrow_mut();
            if state.playing && !state.ticker_active {
                state.ticker_active = true;
                true
            } else {
                false
            }
        };
        if should_register {
            self.runtime.borrow_mut().register_ticker(Box::new(TimelineTicker {
                state: Rc::clone(&self.state),
                done: self.done,
            }));
        }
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

    /// The current timing scale, applied when this timeline is nested.
    pub(crate) fn rate(&self) -> f32 {
        self.state.borrow().rate.abs()
    }
}
