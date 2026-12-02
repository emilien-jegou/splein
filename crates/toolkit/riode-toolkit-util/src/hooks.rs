// Responsibility: use_async — a read that re-fetches on every rebuild, landed through one sync path.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;
use riode_core::reactive::task::{spawn_task_with, AsyncValue, TaskHandle};
use riode_toolkit_common::{clock_of, use_runtime, ClockSlot, Runtime};
use tracing::instrument;

use crate::interop::AsyncLanding;

/// The read side of [`use_async`]: the raw task state plus the landed view of it.
pub struct Async<T: Clone + 'static> {
    /// The task's own state, as the core task pool published it.
    pub state: Signal<AsyncValue<T>>,
    /// The last successful value.
    pub data: Signal<Option<T>>,
    /// Whether a fetch is in flight.
    pub fetching: Signal<bool>,
    /// When the current value landed. `None` means "nothing landed yet".
    pub updated_at: Signal<Option<Instant>>,
}

/// Runs `work` on a worker thread on every rebuild of the owning body.
///
/// A rebuild is a navigation: the previous task is cancelled by the effect
/// teardown and the *new* `work` closure — which captured the new inputs —
/// starts. The work closure is therefore refilled into a slot on every
/// invocation of this hook, not taken once and forgotten; a one-shot slot is
/// what leaves `status == Pending` and `fetching == true` forever after the
/// first rebuild.
///
/// The state lands through a single sync effect (see [`AsyncLanding`]): it is
/// the only reader of `state`, so the owning body never re-subscribes to a
/// task write and only this effect re-runs when one arrives.
///
/// ```ignore
/// let user = use_async(move || fetch_user(id));
/// match user.data.get() {
///     Some(user) => view! { <Profile user=user /> },
///     None if user.fetching.get() => view! { <Spinner /> },
///     None => view! { <Error /> },
/// }
/// ```
pub fn use_async<T, F>(work: F) -> Async<T>
where
    T: Clone + PartialEq + Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let runtime = use_runtime();
    let state = use_signal(AsyncValue::Loading);
    let data = use_signal(None);
    let fetching = use_signal(false);
    let updated_at = use_signal(None);

    // Refilled on every invocation of this body — before the effect below runs,
    // so a rebuild finds fresh work here and re-fetches. A plain slot, not
    // `use_cell`: the work closure is `FnOnce`, and a hook cell would demand
    // `Clone` of it. Core's `use_async` stores its pending work the same way.
    let pending: Rc<RefCell<Option<F>>> = Rc::new(RefCell::new(None));
    *pending.borrow_mut() = Some(work);

    let flight_state = state;
    let flight_runtime = Rc::clone(&runtime);
    use_effect(move || {
        let Some(work) = pending.borrow_mut().take() else {
            return Box::new(|| {}) as Teardown;
        };
        flight_state.set(AsyncValue::Loading);
        let handle = hand_off(&flight_runtime, work, flight_state);
        let slot = Rc::new(RefCell::new(Some(handle)));
        let teardown_slot = Rc::clone(&slot);
        Box::new(move || {
            if let Some(handle) = teardown_slot.borrow_mut().take() {
                handle.cancel();
            }
        }) as Teardown
    });

    // The one sync path. `keep_previous`: a rebuild's refetch must not blank
    // the value on screen while it fetches. The body itself never reads
    // `state` — this effect is its only subscriber.
    let landing = AsyncLanding {
        data,
        fetching,
        updated_at,
        clock: ClockSlot::clone(&clock_of(&runtime)),
    };
    let sync_state = state;
    use_effect(move || {
        let value = sync_state.get();
        landing.land(&value, true);
        Box::new(|| {}) as Teardown
    });

    Async {
        state,
        data,
        fetching,
        updated_at,
    }
}

/// The one external call: `work` is handed to the core task pool and its
/// result is applied back on the UI thread when the tasks are pumped.
#[instrument(skip_all, fields(task = std::any::type_name::<T>()))]
fn hand_off<T, F>(runtime: &Runtime, work: F, state: Signal<AsyncValue<T>>) -> TaskHandle
where
    T: Clone + Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    spawn_task_with(runtime, work, move |value| {
        state.set(match value {
            Ok(value) => AsyncValue::Ready(value),
            Err(error) => AsyncValue::Failed(error),
        });
    })
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod hooks_tests;
