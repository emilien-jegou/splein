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
///
/// **Its state is the cache's, so the writes are the cache's.** `status`,
/// `fetching` and `updated_at` are a bookkeeping contract — a value written into
/// `data` without stamping `updated_at` never goes stale, and `fetching` flipped
/// by hand turns the spinner into a lie nobody clears. `QueryClient::set_data`
/// is the sanctioned write (it stamps, promotes the status and clears the error);
/// everyone else reads through the accessors below. What an app holds is the hook
/// head (`UseQueryCall`), which carries its own signals — the toolkit's idiom —
/// and this type is reachable only as `QueryClient::find`'s answer.
pub struct Entry<K: Key + Send, T: Clone + 'static> {
    /// The key this entry answers for.
    pub(crate) key: K,
    /// The last successful value, kept across a failed refetch.
    pub(crate) data: Signal<Option<T>>,
    /// Where the read stands.
    pub(crate) status: Signal<QueryStatus>,
    /// Whether a fetch is in flight.
    pub(crate) fetching: Signal<bool>,
    /// The last failure, cleared by the next success.
    pub(crate) error: Signal<Option<HookError>>,
    /// When the current value landed. `None` means "must fetch".
    pub(crate) updated_at: Signal<Option<Instant>>,
    /// How long a value stays fresh.
    pub(crate) stale_after: Duration,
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

    /// The key this entry answers for.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// The last successful value, subscribing the reader.
    pub fn data(&self) -> Signal<Option<T>> {
        self.data
    }

    /// Where the read stands.
    pub fn status(&self) -> Signal<QueryStatus> {
        self.status
    }

    /// Whether a fetch is in flight.
    pub fn fetching(&self) -> Signal<bool> {
        self.fetching
    }

    /// The last failure, cleared by the next success.
    pub fn error(&self) -> Signal<Option<HookError>> {
        self.error
    }

    /// When the current value landed; `None` means "must fetch".
    pub fn updated_at(&self) -> Signal<Option<Instant>> {
        self.updated_at
    }

    /// How long a value stays fresh.
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Whether the value on hand is too old to trust.
    pub fn is_stale(&self, now: Instant) -> bool {
        match self.updated_at.get() {
            None => true,
            Some(at) => now.saturating_duration_since(at) > self.stale_after,
        }
    }
}
