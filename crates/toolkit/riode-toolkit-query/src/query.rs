// Responsibility: use_query — the keyed read, its policies, and its handle.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;
use riode_core::reactive::spawn_task_with;
use riode_toolkit_common::{
    cancel, clock_of, set_eq, use_cell, use_runtime, Cancel, Canceller, ClockSlot, Equality,
    HookError, HookResult, Key, Same,
};

use crate::client::use_query_client;
use crate::retry::{retryable, Retry};
use crate::status::QueryStatus;

/// The work a query performs: key in, value or failure out.
///
/// `Send + Sync` because it runs on a worker thread; that is also why an
/// `riode-toolkit-net` client is `Send` — a fetch must be able to carry it.
type Fetch<K, T> = Arc<dyn Fn(&K, &Cancel) -> HookResult<T> + Send + Sync>;

/// A keyed, cached read.
///
/// Two call sites with an equal key read the same signals, so the second one
/// costs nothing: no request, no allocation, no second copy of the value.
pub fn use_query<K: Key + Send>(key: K) -> UseQuery<K> {
    UseQuery { key }
}

/// The first step of [`use_query`]; `.fetch(..)` supplies the work.
pub struct UseQuery<K: Key + Send> {
    key: K,
}

impl<K: Key + Send> UseQuery<K> {
    /// Attaches the work and returns the policy builder.
    pub fn fetch<T, F>(self, fetch: F) -> UseQueryCall<K, T>
    where
        T: Clone + Send + 'static,
        F: Fn(&K, &Cancel) -> HookResult<T> + Send + Sync + 'static,
    {
        UseQueryCall {
            key: self.key,
            fetch: Arc::new(fetch),
            stale_after: Duration::ZERO,
            retry: Retry::never(),
            keep_previous: false,
            enabled: None,
        }
    }
}

/// The policy builder, finished by [`UseQueryCall::call`].
pub struct UseQueryCall<K: Key + Send, T: Clone + Send + 'static> {
    key: K,
    fetch: Fetch<K, T>,
    stale_after: Duration,
    retry: Retry,
    keep_previous: bool,
    enabled: Option<Rc<dyn Fn() -> bool>>,
}

impl<K: Key + Send, T: Clone + Send + 'static> UseQueryCall<K, T> {
    /// How long a landed value is served without refetching. Default: zero, so
    /// a mount always revalidates.
    pub fn stale_after(mut self, window: Duration) -> Self {
        self.stale_after = window;
        self
    }

    /// How a failed fetch is retried.
    pub fn retry(mut self, retry: Retry) -> Self {
        self.retry = retry;
        self
    }

    /// A gate: while the closure is false the query is idle and does not fetch.
    ///
    /// The closure's own reads are the subscription, so a dependent query wakes
    /// when its input appears without any scheduler behind it.
    pub fn when(mut self, enabled: impl Fn() -> bool + 'static) -> Self {
        self.enabled = Some(Rc::new(enabled));
        self
    }

    /// Keeps the previous key's value on screen while the new key fetches.
    pub fn keep_previous(mut self) -> Self {
        self.keep_previous = true;
        self
    }

    /// Reads this key, one flight at a time.
    pub fn call(self) -> Query<T> {
        let runtime = use_runtime();
        let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
        let client = use_query_client();

        let entry = client.entry::<K, T>(&runtime, self.key.clone(), self.stale_after);
        if entry.stale_after != self.stale_after {
            tracing::warn!(
                target: "riode::toolkit",
                key = ?self.key,
                first = ?entry.stale_after,
                second = ?self.stale_after,
                "two call sites asked for different stale_after on one key; the first wins"
            );
        }

        let stale = use_signal(false);
        let previous: Rc<RefCell<Option<T>>> = use_cell(|| None);

        // The value the previous key produced, so a changing key does not blank
        // the list between keystrokes.
        if self.keep_previous && entry.data.get().is_none() {
            if let Some(carried) = previous.borrow().clone() {
                entry.data.set(Some(carried));
            }
        }

        let data = entry.data;
        let status = entry.status;
        let fetching = entry.fetching;
        let error = entry.error;
        let updated_at = entry.updated_at;

        if self.keep_previous {
            let previous = Rc::clone(&previous);
            use_effect(move || {
                let value = data.get();
                *previous.borrow_mut() = value;
                Box::new(|| {}) as Teardown
            });
        }

        let cancel_slot: Rc<RefCell<Option<Canceller>>> = Rc::new(RefCell::new(None));
        let fire = {
            let runtime = Rc::clone(&runtime);
            let clock = clock.clone();
            let fetch = Arc::clone(&self.fetch);
            let key = self.key.clone();
            let schedule = self.retry.schedule();
            let cancel_slot = Rc::clone(&cancel_slot);
            Rc::new(move || {
                // One flight per entry: a second mount during a fetch joins it
                // rather than issuing a duplicate request.
                if fetching.get() {
                    return;
                }
                let (token, canceller) = cancel::channel();
                *cancel_slot.borrow_mut() = Some(canceller);
                fetching.set(true);
                if data.get().is_none() {
                    status.set(QueryStatus::Pending);
                }

                let apply_slot = Rc::clone(&cancel_slot);
                let apply_clock = clock.clone();
                let work_fetch = Arc::clone(&fetch);
                let work_key = key.clone();
                let work_token = token.clone();
                let work_schedule = schedule.clone();
                spawn_task_with(
                    &runtime,
                    move || {
                        let mut outcome = work_fetch(&work_key, &work_token);
                        for delay in &work_schedule {
                            let again = matches!(&outcome, Err(failure) if retryable(failure));
                            if !again {
                                break;
                            }
                            if work_token.is_cancelled() {
                                return Err(HookError::Cancelled);
                            }
                            // Retry gaps are real time on a worker thread; the
                            // reactive clock is not visible from here.
                            std::thread::sleep(*delay);
                            outcome = work_fetch(&work_key, &work_token);
                        }
                        outcome
                    },
                    move |outcome: HookResult<T>| {
                        *apply_slot.borrow_mut() = None;
                        fetching.set(false);
                        match outcome {
                            Ok(value) => {
                                data.set(Some(value));
                                status.set(QueryStatus::Success);
                                error.set(None);
                                updated_at.set(Some(apply_clock.now()));
                            }
                            // A cancelled fetch is not a failure: it is a newer
                            // request replacing this one, or an unmount.
                            Err(HookError::Cancelled) => {}
                            Err(failure) => {
                                error.set(Some(failure));
                                status.set(QueryStatus::Error);
                            }
                        }
                    },
                );
            })
        };

        let enabled = self.enabled.as_ref().map(|gate| gate()).unwrap_or(true);
        let is_stale = entry.is_stale(clock.now());
        stale.set(is_stale);
        if enabled && is_stale {
            (fire)();
        }

        Query {
            data,
            status,
            fetching,
            stale,
            error,
            updated_at,
            fire,
            cancel_slot,
        }
    }
}

/// A live read: the signals to render from, and the commands to poke it.
#[derive(Clone)]
pub struct Query<T: Clone + 'static> {
    /// The last successful value, kept across a failed refetch.
    pub data: Signal<Option<T>>,
    /// Where the read stands.
    pub status: Signal<QueryStatus>,
    /// Whether a fetch is in flight.
    pub fetching: Signal<bool>,
    /// Whether the value is older than `stale_after` (or was invalidated).
    pub stale: Signal<bool>,
    /// The last failure.
    pub error: Signal<Option<HookError>>,
    /// When the current value landed.
    pub updated_at: Signal<Option<Instant>>,
    fire: Rc<dyn Fn()>,
    cancel_slot: Rc<RefCell<Option<Canceller>>>,
}

impl<T: Clone + 'static> Query<T> {
    /// Fetches now, ignoring `stale_after`.
    pub fn refetch(&self) {
        (self.fire)()
    }

    /// Abandons the in-flight fetch, leaving the value on hand.
    pub fn cancel(&self) {
        if let Some(canceller) = self.cancel_slot.borrow_mut().take() {
            canceller.cancel();
        }
    }

    /// A projection that only wakes its readers when `equality` says it changed.
    ///
    /// Without the policy a `String` or `Vec` projection is a fresh allocation
    /// on every refetch, so every poll looks like a change and the list flickers.
    pub fn select<U: Same + Clone + 'static>(
        &self,
        project: impl Fn(&T) -> U + 'static,
        equality: Equality,
    ) -> Signal<Option<U>> {
        let selected = use_signal(None::<U>);
        let data = self.data;
        use_effect(move || {
            let next = data.get().map(|value| project(&value));
            set_eq(&selected, next, equality);
            Box::new(|| {}) as Teardown
        });
        selected
    }
}
