// Responsibility: One cached read — the signals that *are* its state.

use std::time::{Duration, Instant};

use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{HookError, Key, Runtime};

use crate::status::QueryStatus;

/// One cached read.
///
/// The entry holds signals rather than a value plus watchers, because a signal
/// is already runtime-scoped and shared: two call sites with the same key read
/// the same signals, and a component that unmounts cannot take the cache with
/// it. Everything below the hook is therefore a normal `Signal` write.
pub struct Entry<K: Key + Send, T: Clone + 'static> {
    /// The key this entry answers for.
    pub key: K,
    /// The last successful value, kept across a failed refetch.
    pub data: Signal<Option<T>>,
    /// Where the read stands.
    pub status: Signal<QueryStatus>,
    /// Whether a fetch is in flight.
    pub fetching: Signal<bool>,
    /// The last failure, cleared by the next success.
    pub error: Signal<Option<HookError>>,
    /// When the current value landed. `None` means "must fetch".
    pub updated_at: Signal<Option<Instant>>,
    /// How long a value stays fresh.
    pub stale_after: Duration,
}

impl<K: Key + Send, T: Clone + 'static> Entry<K, T> {
    /// Creates the entry's signals on `runtime`.
    ///
    /// A second call site asking for a different `stale_after` cannot change
    /// this: the first mount wins, and the hook reports the disagreement.
    pub fn new(runtime: &Runtime, key: K, stale_after: Duration) -> Self {
        Self {
            key,
            data: Signal::new(std::rc::Rc::clone(runtime), None),
            status: Signal::new(std::rc::Rc::clone(runtime), QueryStatus::Idle),
            fetching: Signal::new(std::rc::Rc::clone(runtime), false),
            error: Signal::new(std::rc::Rc::clone(runtime), None),
            updated_at: Signal::new(std::rc::Rc::clone(runtime), None),
            stale_after,
        }
    }

    /// Whether the value on hand is too old to trust.
    pub fn is_stale(&self, now: Instant) -> bool {
        match self.updated_at.get() {
            None => true,
            Some(at) => now.saturating_duration_since(at) > self.stale_after,
        }
    }
}
