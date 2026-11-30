// Responsibility: One flight per key — the spawn, the retry ladder, and the apply.

// Extracted from `query` for two reasons: the arming closure was the longest
// function in the crate, and the *policy* it encodes is worth reading on its own
// — one flight per entry, a retry ladder that sleeps on the worker, and an apply
// step that never touches a signal from the worker thread.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use riode_core::reactive::signal::Signal;
use riode_core::reactive::spawn_task_with;
use riode_toolkit_common::{cancel, Cancel, Canceller, ClockSlot, HookError, HookResult, Key, Runtime};

use crate::retry::retryable;
use crate::status::QueryStatus;

/// The work a query performs: key in, value or failure out.
pub(crate) type Fetch<K, T> = Arc<dyn Fn(&K, &Cancel) -> HookResult<T> + Send + Sync>;

/// Everything one keyed read needs to issue its request and land the result.
pub(crate) struct Flight<K: Key + Send, T: Clone + Send + 'static> {
    pub(crate) runtime: Runtime,
    pub(crate) clock: ClockSlot,
    pub(crate) fetch: Fetch<K, T>,
    pub(crate) key: K,
    pub(crate) schedule: Vec<Duration>,
    pub(crate) cancel_slot: Rc<RefCell<Option<Canceller>>>,
    /// Which run this call site is on. See [`Query::cancel`].
    pub(crate) generation: Rc<RefCell<u64>>,
    pub(crate) data: Signal<Option<T>>,
    pub(crate) status: Signal<QueryStatus>,
    pub(crate) fetching: Signal<bool>,
    pub(crate) error: Signal<Option<HookError>>,
    pub(crate) updated_at: Signal<Option<Instant>>,
}

impl<K: Key + Send, T: Clone + Send + 'static> Flight<K, T> {
    /// The command that starts a fetch, or joins the one in flight.
    ///
    /// One flight per entry: a second mount during a fetch watches the same
    /// `fetching` signal instead of issuing a duplicate request.
    pub(crate) fn arm(&self) -> Rc<dyn Fn()> {
        let runtime = self.runtime.clone();
        let clock = self.clock.clone();
        let fetch = Arc::clone(&self.fetch);
        let key = self.key.clone();
        let schedule = self.schedule.clone();
        let cancel_slot = Rc::clone(&self.cancel_slot);
        let generation = Rc::clone(&self.generation);
        let data = self.data;
        let status = self.status;
        let fetching = self.fetching;
        let error = self.error;
        let updated_at = self.updated_at;

        Rc::new(move || {
            if fetching.get() {
                return;
            }
            let run_id = {
                let mut generation = generation.borrow_mut();
                *generation += 1;
                *generation
            };
            let (token, canceller) = cancel::channel();
            *cancel_slot.borrow_mut() = Some(canceller);
            fetching.set(true);
            if data.get().is_none() {
                status.set(QueryStatus::Pending);
            }

            let apply_slot = Rc::clone(&cancel_slot);
            let apply_generation = Rc::clone(&generation);
            let apply_clock = clock.clone();
            let work_fetch = Arc::clone(&fetch);
            let work_key = key.clone();
            let work_token = token.clone();
            let work_schedule = schedule.clone();
            spawn_task_with(
                &runtime,
                move || run(work_fetch, work_key, work_token, work_schedule),
                move |outcome: HookResult<T>| {
                    // A cancelled or superseded run must not publish. Its token
                    // fired, but a body blocked in a call may never have looked:
                    // writing here would clobber the newer run's value, or the
                    // `Idle` a cancel just wrote.
                    if *apply_generation.borrow() != run_id {
                        return;
                    }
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
                        // request replacing this one, or an unmount. It must not
                        // leave `Pending` behind either, or a view that renders
                        // from `status` shows a spinner with nothing behind it.
                        Err(HookError::Cancelled) => {
                            if data.get().is_none() {
                                status.set(QueryStatus::Idle);
                            }
                        }
                        Err(failure) => {
                            error.set(Some(failure));
                            status.set(QueryStatus::Error);
                        }
                    }
                },
            );
        })
    }
}

/// The worker's body: one attempt, then the retry ladder.
///
/// The sleeps happen here, on the worker thread, because a retry gap is real
/// time — the reactive clock is not visible from this side.
fn run<K: Key + Send, T: Send + 'static>(
    fetch: Fetch<K, T>,
    key: K,
    token: Cancel,
    schedule: Vec<Duration>,
) -> HookResult<T> {
    let mut outcome = fetch(&key, &token);
    for delay in &schedule {
        if !matches!(&outcome, Err(failure) if retryable(failure)) {
            break;
        }
        if token.is_cancelled() {
            return Err(HookError::Cancelled);
        }
        std::thread::sleep(*delay);
        // Re-check after the gap: a cancel that arrives mid-backoff is exactly
        // the case this ladder would otherwise ignore for up to ten seconds.
        if token.is_cancelled() {
            return Err(HookError::Cancelled);
        }
        outcome = fetch(&key, &token);
    }
    outcome
}
