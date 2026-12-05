// Responsibility: Clock-driven time-shaped hooks — debounce, throttle, countdown, stopwatch.

// Every hook here polls the runtime's injected clock on a coarse interval
// instead of sleeping on a thread. That is what makes the whole family testable:
// a test advances a `ManualClock` and the next tick observes the deadline.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;

use riode_toolkit_common::{clock_of, use_cell, use_interval_once, use_runtime, ClockSlot};

/// How often a hook polling `window` re-checks its deadline.
///
/// A quarter of the window, floored at 1 ms and capped at 30 ms: a 200 ms
/// debounce polls every 30 ms, a 20 ms one every 5 ms.
fn tick_of(window: Duration) -> f32 {
    (window.as_secs_f32() / 4.0).clamp(0.001, 0.03)
}

/// A value that settles only after `window` has passed without a new write.
///
/// Debouncing is a property of a *value*, not of a callback: the value form has
/// no stale-closure bug, and the caller keeps reading a `Signal`.
pub fn use_debounced<T: Clone + 'static>(source: &Signal<T>, window: Duration) -> Signal<T> {
    let runtime = use_runtime();
    let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
    let settled = use_signal(source.get());
    // The write waiting for its window: the value and when it arrived.
    let pending: Rc<RefCell<Option<(T, Instant)>>> = use_cell(|| None);

    let source = *source;
    // In an effect, not straight from the body: `watch` adds a subscriber per
    // call, so arming it per build stacks one per rebuild for the life of the
    // view.
    let watch_clock = clock.clone();
    let watch_pending = Rc::clone(&pending);
    use_effect(move || {
        let pending = Rc::clone(&watch_pending);
        let clock = watch_clock.clone();
        let mut watch = Some(source.watch(move |value| {
            *pending.borrow_mut() = Some((value.clone(), clock.now()));
        }));
        // The watch is this effect's, so the effect's teardown disposes it: an effect
        // that re-runs (its dependencies changed) used to stack a second subscriber
        // on the source and leave the first one live.
        Box::new(move || {
            if let Some(mut watch) = watch.take() {
                watch.dispose();
            }
        }) as Teardown
    });

    use_interval_once(tick_of(window), move || {
        let due = pending
            .borrow()
            .as_ref()
            .map(|(_, at)| clock.elapsed_since(*at) >= window)
            .unwrap_or(false);
        if !due {
            return;
        }
        let next = pending.borrow_mut().take();
        if let Some((value, _)) = next {
            settled.set(value);
        }
    });

    settled
}

/// A value that updates at most once per `window`, leading edge first.
pub fn use_throttled<T: Clone + 'static>(source: &Signal<T>, window: Duration) -> Signal<T> {
    let runtime = use_runtime();
    let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
    let emitted = use_signal(source.get());
    // (last emission, value waiting for the window to close)
    let state: Rc<RefCell<(Option<Instant>, Option<T>)>> = use_cell(|| (None, None));

    let source = *source;
    let watch_clock = clock.clone();
    let watch_state = Rc::clone(&state);
    use_effect(move || {
        let state = Rc::clone(&watch_state);
        let clock = watch_clock.clone();
        let mut watch = Some(source.watch(move |value| {
            let ready = match state.borrow().0 {
                Some(last) => clock.elapsed_since(last) >= window,
                None => true,
            };
            if ready {
                emitted.set(value.clone());
                state.borrow_mut().0 = Some(clock.now());
            } else {
                state.borrow_mut().1 = Some(value.clone());
            }
        }));
        Box::new(move || {
            if let Some(mut watch) = watch.take() {
                watch.dispose();
            }
        }) as Teardown
    });

    use_interval_once(tick_of(window), move || {
        let due = match state.borrow().0 {
            Some(last) => clock.elapsed_since(last) >= window,
            None => false,
        };
        if !due {
            return;
        }
        let queued = state.borrow_mut().1.take();
        if let Some(value) = queued {
            emitted.set(value);
            state.borrow_mut().0 = Some(clock.now());
        }
    });

    emitted
}

/// A deadline as reactive state.
#[derive(Clone, Copy)]
pub struct Countdown {
    /// Time left until `deadline`, floored at zero.
    pub remaining: Signal<Duration>,
    /// Whether the deadline has passed.
    pub expired: Signal<bool>,
}

/// Counts down to `deadline`, checking the injected clock on a coarse tick.
pub fn use_countdown(deadline: Instant) -> Countdown {
    let runtime = use_runtime();
    let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
    // Seeded from the clock, not written during the body: a write while the
    // body runs dirties every subscriber mid-build, which costs another pass
    // this frame for a value the ticker is about to publish anyway.
    let left = deadline.saturating_duration_since(clock.now());
    let remaining = use_signal(left);
    let expired = use_signal(left.is_zero());

    use_interval_once(0.25, move || {
        let left = deadline.saturating_duration_since(clock.now());
        remaining.set_if_changed(left);
        expired.set_if_changed(left.is_zero());
    });

    Countdown { remaining, expired }
}

/// An elapsed-time counter with start, stop and reset.
///
/// `Clone`, not `Copy`: it carries the runtime's clock slot.
#[derive(Clone)]
pub struct Stopwatch {
    /// Total elapsed time, live while running.
    elapsed: Signal<Duration>,
    running: Signal<bool>,
    accumulated: Signal<Duration>,
    started_at: Signal<Option<Instant>>,
    clock: ClockSlot,
}

impl Stopwatch {
    /// Time measured so far.
    pub fn elapsed(&self) -> Signal<Duration> {
        self.elapsed
    }

    /// Whether it is running.
    pub fn running(&self) -> Signal<bool> {
        self.running
    }

    /// Starts timing (a no-op when already running).
    pub fn start(&self) {
        if self.running.get() {
            return;
        }
        self.started_at.set(Some(self.clock.now()));
        self.running.set(true);
    }

    /// Stops timing, folding the current run into the accumulated total.
    ///
    /// A watch whose run was rebased away (see [`Stopwatch::reset`]) still
    /// stops: it folds nothing in, it just leaves the running state.
    pub fn stop(&self) {
        let total = match self.started_at.get() {
            Some(started) => self.accumulated.get() + self.clock.elapsed_since(started),
            None => self.accumulated.get(),
        };
        self.accumulated.set(total);
        self.started_at.set(None);
        self.running.set(false);
        self.elapsed.set(total);
    }

    /// Stops and returns to zero. A running watch keeps running from zero.
    pub fn reset(&self) {
        self.accumulated.set(Duration::ZERO);
        // A running watch is rebased, not disarmed: clearing `started_at` while
        // `running` stays true would leave the ticker nothing to read and both
        // `start` (already running) and `stop` (no start to fold) unable to
        // recover it.
        if self.running.get() {
            self.started_at.set(Some(self.clock.now()));
        } else {
            self.started_at.set(None);
        }
        self.elapsed.set(Duration::ZERO);
    }
}

/// An elapsed-time counter with start, stop and reset.
pub fn use_stopwatch() -> Stopwatch {
    let runtime = use_runtime();
    let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
    let elapsed = use_signal(Duration::ZERO);
    let running = use_signal(false);
    let accumulated = use_signal(Duration::ZERO);
    let started_at = use_signal(Option::<Instant>::None);

    let ticking = clock.clone();
    use_interval_once(0.05, move || {
        if !running.get() {
            return;
        }
        if let Some(started) = started_at.get() {
            elapsed.set(accumulated.get() + ticking.elapsed_since(started));
        }
    });

    Stopwatch {
        elapsed,
        running,
        accumulated,
        started_at,
        clock,
    }
}

/// A polling tick that only runs its action while `condition` holds.
///
/// The `Poll::Every` shape with a lease the caller controls: a widget that
/// scrolled off screen stops polling without unmounting.
pub fn use_interval_when(
    condition: impl Fn() -> bool + 'static,
    period: Duration,
    action: impl Fn() + 'static,
) {
    use_interval_once(period.as_secs_f32().max(0.001), move || {
        if condition() {
            action();
        }
    });
}

/// Whether `last_activity` is further back than `threshold` — an idle signal.
///
/// Not an interval: idle is the *absence* of events, so it is a fact about a
/// timestamp somebody else feeds, not a timer this crate can start.
pub fn use_idle(last_activity: &Signal<Instant>, threshold: Duration) -> Signal<bool> {
    let runtime = use_runtime();
    let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
    let idle = use_signal(false);
    let last = *last_activity;

    use_interval_once(tick_of(threshold), move || {
        idle.set_if_changed(clock.elapsed_since(last.get()) >= threshold);
    });

    idle
}

#[cfg(test)]
#[path = "timed_tests.rs"]
mod timed_tests;
