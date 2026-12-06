// Responsibility: A last-write-wins value with at most one job draining it.

// A slider drag is one gesture, not one message per pixel. Written per call
// site, a drag becomes a thread per pixel, or a discipline the drag handler is
// asked to keep ("only set the volume every 50ms") that the next call site does
// not know about. Here the discipline is a type: the caller overwrites the value
// it wants, and exactly one drain walks it forward. The state is shared through
// an `Arc`, so the reactive thread writes and the worker reads the same slot.

use std::sync::Arc;

use parking_lot::Mutex;

/// The two fields, together under one lock: a value not yet taken, and whether
/// a job is already draining.
struct State<T> {
    pending: Option<T>,
    in_flight: bool,
}

/// A last-write-wins value with at most one job draining it.
///
/// `Clone` is another handle on the same slot, which is how the off-thread
/// drain and the reactive-thread caller share it.
pub struct Latest<T> {
    state: Arc<Mutex<State<T>>>,
}

impl<T> Clone for Latest<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Latest<T> {
    /// An empty slot with nothing in flight.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                pending: None,
                in_flight: false,
            })),
        }
    }

    /// Offers a value, replacing any value not yet taken.
    ///
    /// Returns `true` when the caller must start the drain, because nothing was
    /// draining; `false` means a running drain will pick this value up. That
    /// second answer is the point — a drag calls this per pixel and submits once.
    pub fn offer(&self, value: T) -> bool {
        let mut state = self.state.lock();
        state.pending = Some(value);
        !std::mem::replace(&mut state.in_flight, true)
    }

    /// Takes the newest value, or ends the drain when there is none.
    ///
    /// `None` clears the in-flight flag, so the next [`Latest::offer`] starts a
    /// new drain. A drain is `while let Some(value) = latest.take() { … }`, which
    /// therefore always terminates.
    pub fn take(&self) -> Option<T> {
        let mut state = self.state.lock();
        match state.pending.take() {
            Some(value) => Some(value),
            None => {
                state.in_flight = false;
                None
            }
        }
    }

    /// Whether a drain is in flight (tests, devtools).
    pub fn in_flight(&self) -> bool {
        self.state.lock().in_flight
    }
}

#[cfg(test)]
#[path = "latest_tests.rs"]
mod tests;
