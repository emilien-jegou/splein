// Responsibility: Landing an async result into signals — timestamps are events, values are state.

use std::time::Instant;

use riode_core::reactive::signal::Signal;
use riode_core::reactive::task::AsyncValue;
use riode_toolkit_common::{ClockSlot, Runtime};

/// The write half of an async read: where a landed [`AsyncValue`] goes.
///
/// The signals are plain `Signal`s so any hook — [`crate::hooks::use_async`],
/// the query crate, a hand-rolled loader — can own the state and delegate only
/// the landing policy to this type.
///
/// The landing policy, in two sentences: the *value* is state, written with
/// `set_if_changed` so an identical payload does not re-notify its readers;
/// the *landing* is an event, so `updated_at` is written unconditionally and
/// moves even when the payload does not. Two relands of the same payload in
/// one clock tick are still two landings.
#[derive(Clone)]
pub struct AsyncLanding<T: Clone + 'static> {
    /// The last successful value. Blanked on `Loading`/`Failed` when
    /// `keep_previous` is false.
    pub data: Signal<Option<T>>,
    /// Whether a fetch is in flight.
    pub fetching: Signal<bool>,
    /// When the current value landed. `None` means "no current value".
    pub updated_at: Signal<Option<Instant>>,
    /// The clock the landing timestamp reads.
    pub clock: ClockSlot,
}

impl<T: Clone + PartialEq + 'static> AsyncLanding<T> {
    /// Creates the landing's signals on `runtime`.
    pub fn new(runtime: &Runtime, clock: ClockSlot) -> Self {
        Self {
            data: Signal::new(std::rc::Rc::clone(runtime), None),
            fetching: Signal::new(std::rc::Rc::clone(runtime), false),
            updated_at: Signal::new(std::rc::Rc::clone(runtime), None),
            clock,
        }
    }

    /// Lands `value` into the signals.
    ///
    /// With `keep_previous` the previous value and its timestamp stay on
    /// screen while the next fetch is in flight or has failed; without it a
    /// non-`Ready` landing blanks both, so the age of the current data can
    /// never read a value that no longer exists.
    pub fn land(&self, value: &AsyncValue<T>, keep_previous: bool) {
        match value {
            AsyncValue::Ready(next) => {
                // The data itself is state: an identical payload is a no-op
                // write and no reader is re-notified.
                self.data.set_if_changed(Some(next.clone()));
                // A landing is an event: the timestamp moves even for an
                // identical payload, so a stale-time reader always sees the
                // freshest landing, not the first one that produced this value.
                self.updated_at.set(Some(self.clock.now()));
                self.fetching.set(false);
            }
            AsyncValue::Loading => {
                self.fetching.set(true);
                if !keep_previous {
                    self.blank();
                }
            }
            AsyncValue::Failed(_) => {
                self.fetching.set(false);
                if !keep_previous {
                    self.blank();
                }
            }
        }
    }

    /// Blanks the value and its landing timestamp together.
    fn blank(&self) {
        self.data.set_if_changed(None);
        self.updated_at.set(None);
    }
}

#[cfg(test)]
#[path = "interop_tests.rs"]
mod interop_tests;
