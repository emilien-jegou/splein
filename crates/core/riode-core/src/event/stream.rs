// Responsibility: The event stream a subscription hands back — the events seen, as reactive signals.

use std::rc::Rc;

use super::imports::*;
use std::cell::RefCell;

/// A stream of one event type, read as signals.
///
/// A subscription has to answer two different questions, and both are reads: *what arrived last*
/// (draw a toast, play a sound) and *how many arrived* (an effect that must run per event, or a
/// `Computed` that derives from the count). So the stream publishes the whole thing as two signals —
/// `latest` and `count` — and nothing in it is a callback the caller has to remember to cancel: the
/// signals live as long as the scope that made them, exactly like every other signal here.
///
/// `count` is the one to depend on from a `Computed` or an effect: it changes on every event, where
/// `latest` does not change when the same payload arrives twice.
#[derive(Clone)]
pub struct EventStream<T: 'static> {
    latest: Signal<Option<Rc<T>>>,
    count: Signal<u64>,
}

impl<T: Clone + 'static> EventStream<T> {
    /// Creates an empty stream on `runtime`. Called by the subscription, not by client code.
    pub(crate) fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            latest: Signal::new(Rc::clone(&runtime), None),
            count: Signal::new(runtime, 0),
        }
    }

    /// Publishes one event. Called from the listener the subscription registered.
    pub(crate) fn push(&self, event: &T) {
        self.latest.set(Some(Rc::new(event.clone())));
        self.count.set(self.count.get() + 1);
    }

    /// The last event seen, or `None` before the first one.
    pub fn latest(&self) -> Option<Rc<T>> {
        self.latest.get()
    }

    /// How many events have been seen on this stream.
    pub fn count(&self) -> u64 {
        self.count.get()
    }

    /// The count as a signal, for an effect or a `Computed` to depend on.
    pub fn epoch(&self) -> Signal<u64> {
        self.count
    }

    /// Runs `on_event` for each event from now on.
    ///
    /// The callback fires on the write, in the frame that delivered the event, so a handler that
    /// mutates state from it does so before the next layout. Returns the subscription: a stream
    /// owned by a long-lived object is not swept by any rebuild, so the handle is how its owner
    /// stops it.
    pub fn on(&self, on_event: impl Fn(&T) + 'static) -> crate::reactive::watch::Watch {
        self.latest.watch(move |value| {
            if let Some(event) = value.as_ref() {
                on_event(event.as_ref());
            }
        })
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod stream_tests;
