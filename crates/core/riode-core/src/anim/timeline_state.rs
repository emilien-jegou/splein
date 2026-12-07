// Responsibility: Timeline internals — the shared cursor state, the per-frame
// ticker that advances it, the constructor, and the finish future.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use super::imports::*;
use super::snap::SnapState;
use super::timeline::{TimelineHandle, TimelineStep, TimelineWrites};

/// The shared, cursor-owning state of a timeline.
pub(super) struct TimelineState {
    pub(super) steps: Vec<Rc<TimelineStep>>,
    pub(super) total: f32,
    pub(super) cursor: f32,
    pub(super) rate: f32,
    pub(super) playing: bool,
    pub(super) finished: bool,
    pub(super) ticker_active: bool,
    /// Whole-timeline replays still owed after this pass (A4's
    /// repeat-on-timeline; `u32::MAX` = forever). A manual `seek(1.0)` is
    /// terminal and never spends one.
    pub(super) remaining_repeats: u32,
    /// Seconds to hold at the end between two passes (`repeat_delay`).
    pub(super) repeat_delay: f32,
    /// Seconds still owed of that hold — `repeat_delay` at each wrap, counted down by the ticker
    /// while the timeline rests on its last frame.
    pub(super) repeat_wait: f32,
}

impl TimelineState {
    /// Collects each step's value at the cursor without invoking user code.
    pub(super) fn evaluate(&self) -> (bool, TimelineWrites) {
        let mut settled = true;
        let writes = self
            .steps
            .iter()
            .map(|step| {
                let local = (self.cursor - step.start).max(0.0);
                let (value, step_settled) = step.sample_at(local);
                settled &= step_settled;
                (Rc::clone(&step.write), value)
            })
            .collect();
        (settled, writes)
    }
}

/// Advances a playing timeline once per frame.
pub(super) struct TimelineTicker {
    pub(super) state: Rc<RefCell<TimelineState>>,
    pub(super) done: Signal<bool>,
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
        state.cursor = state.cursor.max(0.0);
        let (settled, writes) = state.evaluate();
        let finished = at_start || (at_end && settled);
        if finished && at_end && state.remaining_repeats > 0 {
            // A repeat is owed. With a `repeat_delay` the timeline rests on its last frame for
            // that long first — the gap between two pulses, not a pause inside one — and the
            // hold is counted down here, so no second ticker owns the wait.
            if state.repeat_wait > 0.0 {
                state.repeat_wait -= dt;
                if state.repeat_wait > 0.0 {
                    state.cursor = state.total;
                    drop(state);
                    for (write, value) in writes {
                        write(value);
                    }
                    return true;
                }
            }
            // Wrap to the top and keep playing. `done` stays false so no
            // `finished()` awaiter wakes early.
            state.remaining_repeats -= 1;
            state.repeat_wait = state.repeat_delay;
            state.cursor = 0.0;
            state.finished = false;
            drop(state);
            for (write, value) in writes {
                write(value);
            }
            return true;
        }
        if finished {
            state.playing = false;
            state.finished = true;
            state.ticker_active = false;
        }
        drop(state);
        for (write, value) in writes {
            write(value);
        }
        if finished {
            self.done.set(true);
            return false;
        }
        true
    }

    fn is_active(&self) -> bool {
        self.state.borrow().playing
    }
}

pub(super) struct FinishedFuture {
    pub(super) handle: TimelineHandle,
    pub(super) armed: bool,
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
    /// Builds a running timeline.
    ///
    /// `labels` arrive in seconds, where the builder recorded them; a playhead
    /// is a fraction of the total, so the conversion happens here, once, and
    /// nothing downstream has to know the timeline's length.
    pub(crate) fn start(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        steps: Vec<Rc<TimelineStep>>,
        total: f32,
        labels: Vec<(String, f32)>,
    ) -> Self {
        let labels = labels
            .into_iter()
            .map(|(name, at)| {
                let fraction = if total > 0.0 {
                    (at / total).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (name, fraction)
            })
            .collect();
        let skip = crate::anim::config::skip_animations();
        let done = Signal::new(Rc::clone(&runtime), skip);
        let state = Rc::new(RefCell::new(TimelineState {
            steps,
            total,
            cursor: if skip { total } else { 0.0 },
            rate: 1.0,
            playing: !skip,
            finished: skip || total <= 0.0,
            ticker_active: !skip,
            remaining_repeats: 0,
            repeat_delay: 0.0,
            repeat_wait: 0.0,
        }));
        if skip {
            let writes = state.borrow().evaluate().1;
            for (write, value) in writes {
                write(value);
            }
        } else {
            runtime.borrow_mut().register_ticker(Box::new(TimelineTicker {
                state: Rc::clone(&state),
                done,
            }));
        }
        Self {
            state,
            done,
            runtime,
            snap: Rc::new(SnapState::new(labels)),
        }
    }
}
