// Responsibility: `use_resource` — a future owned by a component instance, polled at frame seams.
//
// The model is the reactive graph's own, not an executor's. A resource is not work on a worker
// thread: it is a future polled on the UI thread at frame boundaries, so a read inside it is an
// ordinary tracked read and its dependencies are the signals its *last* poll touched. Change one and
// the work restarts; an unrelated write does not, because nothing else can wake it.
//
// Three pieces, each with one job:
//
// - the **effect** is the dependency edge. Its body starts the work, and because an effect's
//   dependency set is what its last run read (the runtime drops the previous set before a run), the
//   signals read while the future is built become what restarts it.
// - the **ticker** is the continuation. A future that is not finished is re-polled once per frame,
//   with its `Waker` being a no-op — which is honest: riode has no async runtime, so "waiting" means
//   "ask again next frame", and the work must not block.
// - the **cell** owns the future. Replacing it drops the old one, and for a future that *is* the
//   cancellation: there is no token, no thread, and no late result to reject, because the work
//   cannot run anywhere the cell is not.
//
// The previous-value policy, stated because it is observable: a restart clears the resolved value
// and publishes `Pending`. A tooltip that keeps showing yesterday's answer while the new one is
// computed is a *policy*, and this hook does not choose it for the app — an app that wants
// stale-while-revalidate keeps its own signal and writes it from the resource's result.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use super::effect::Effect;
use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use super::id::SubscriberId;
use super::observer::Observer;
use super::runtime::ReactiveRuntime;
use super::signal::Signal;
use super::ticker::Ticker;

/// What a resource is doing, as of this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Resource<T, E> {
    /// Started, no answer yet.
    Pending,
    /// The work finished with a value.
    Ready(T),
    /// The work finished with the application's own error, kept typed.
    Failed(E),
    /// The work could not finish at all — it panicked. Not the app's error path, and not silence:
    /// a resource that stops without saying so is a spinner nobody can explain.
    Broken(String),
}

/// The future a resource owns, erased so the cell's type does not mention the closure's.
type Next<T, E> = Pin<Box<dyn Future<Output = Result<T, E>>>>;

/// The instance-owned half: the state, the current future, and the two things that drive it.
struct Driver<T: 'static, E: 'static> {
    state: Signal<Resource<T, E>>,
    /// This build's producer, replaced on every rebuild so a prop captured by the closure is the
    /// current one rather than the one the first build saw.
    run: RefCell<Rc<dyn Fn() -> Next<T, E>>>,
    future: RefCell<Option<Next<T, E>>>,
    /// The effect whose dependency set the polls publish into.
    effect: Cell<Option<SubscriberId>>,
    /// Mirrors "a future is in flight" for [`Ticker::is_active`], which may not read a signal.
    pending: Cell<bool>,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// Kept alive: dropping the effect would drop the dependency edge, and the resource with it.
    _effect: RefCell<Option<Effect>>,
}

impl<T: 'static, E: 'static> Clone for Driver<T, E> {
    fn clone(&self) -> Self {
        Self {
            state: self.state,
            run: RefCell::new(Rc::clone(&self.run.borrow())),
            future: RefCell::new(None),
            effect: Cell::new(self.effect.get()),
            pending: Cell::new(self.pending.get()),
            runtime: Rc::clone(&self.runtime),
            _effect: RefCell::new(None),
        }
    }
}

/// A resource's handle: the state to read, and the two controls.
#[derive(Clone)]
pub struct ResourceHandle<T: 'static, E: 'static> {
    state: Signal<Resource<T, E>>,
    driver: Rc<Driver<T, E>>,
}

impl<T: Clone + 'static, E: Clone + 'static> ResourceHandle<T, E> {
    /// The state as a signal — bind it, `map` it, read it in a `view!`.
    pub fn state(&self) -> Signal<Resource<T, E>> {
        self.state
    }

    /// The state as of this frame.
    pub fn get(&self) -> Resource<T, E> {
        self.state.get()
    }

    /// Whether a run is in flight.
    pub fn is_pending(&self) -> bool {
        self.driver.pending.get()
    }

    /// Abandons the run in flight and starts a new one.
    ///
    /// Dropping the future *is* the cancellation; this is the same operation with a successor, which
    /// is also what a retry button is.
    pub fn restart(&self) {
        start(&self.driver);
    }

    /// Abandons the run in flight, leaving the last state as it stands.
    pub fn cancel(&self) {
        self.driver.future.borrow_mut().take();
        self.driver.pending.set(false);
    }
}

/// The state is the handle's read, so `user()` is the read spelling.
///
/// The same call syntax a signal and a derivation have: one shape for every handle an app reads,
/// which is what lets `match user() { … }` be the branch between children.
impl<T: Clone + 'static, E: Clone + 'static> FnOnce<()> for ResourceHandle<T, E> {
    type Output = Resource<T, E>;

    extern "rust-call" fn call_once(self, _: ()) -> Resource<T, E> {
        self.get()
    }
}

impl<T: Clone + 'static, E: Clone + 'static> FnMut<()> for ResourceHandle<T, E> {
    extern "rust-call" fn call_mut(&mut self, _: ()) -> Resource<T, E> {
        self.get()
    }
}

impl<T: Clone + 'static, E: Clone + 'static> Fn<()> for ResourceHandle<T, E> {
    extern "rust-call" fn call(&self, _: ()) -> Resource<T, E> {
        self.get()
    }
}

/// Runs `run` as this instance's work, restarting it when what it read changes.
///
/// ```ignore
/// let user = use_resource(move || async move { fetch_user(user_id()).await });
/// match user() {
///     Resource::Pending => …,
///     Resource::Ready(user) => …,
///     Resource::Failed(error) => …,
///     Resource::Broken(why) => …,
/// }
/// ```
///
/// Starts on the first build and restarts when a signal its last poll read changes. A rebuild that
/// changes nothing does not restart it — the producer is replaced and the run in flight keeps going.
/// Reads performed before the first `await` are dependencies; reads after an `await` are too, because
/// every poll publishes into the same effect.
#[track_caller]
pub fn use_resource<T, E, F, Fut>(run: F) -> ResourceHandle<T, E>
where
    T: Clone + 'static,
    E: Clone + 'static,
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<T, E>> + 'static,
{
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let runtime = scope.runtime();
    let producer: Rc<dyn Fn() -> Next<T, E>> = Rc::new(move || Box::pin(run()));

    if scope.is_stable() {
        if let Some(driver) = recall_value::<Rc<Driver<T, E>>>(&scope, slot) {
            // A rebuild hands the instance this build's closure and nothing else: the run in flight
            // is left alone, which is what keeps a rebuild from being a restart.
            *driver.run.borrow_mut() = producer;
            return ResourceHandle {
                state: driver.state,
                driver,
            };
        }
    }

    let state = Signal::new(Rc::clone(&runtime), Resource::Pending);
    let driver = Rc::new(Driver {
        state,
        run: RefCell::new(producer),
        future: RefCell::new(None),
        effect: Cell::new(None),
        pending: Cell::new(false),
        runtime: Rc::clone(&runtime),
        _effect: RefCell::new(None),
    });

    // The dependency edge, and the first start: `Effect::new` runs its body now, inside its own
    // observer, so the reads that build the future are the reads that will restart it.
    let starting = Rc::clone(&driver);
    let effect = Effect::new(Rc::clone(&runtime), move || start(&starting));
    driver.effect.set(Some(effect.id()));
    *driver._effect.borrow_mut() = Some(effect);

    runtime.borrow_mut().register_ticker_for(
        &scope.instance,
        Box::new(DriverTicker {
            driver: Rc::clone(&driver),
        }),
    );

    if scope.is_stable() {
        remember_value(&scope, slot, &driver);
    }
    ResourceHandle { state, driver }
}

/// Builds this run's future and polls it once, right away, so a future that is already ready is
/// ready on the first frame instead of the second.
fn start<T: Clone + 'static, E: Clone + 'static>(driver: &Driver<T, E>) {
    // The stated policy, and the first write of every run: a new run has no answer yet, so the
    // previous answer stops being the state *before* the work that will replace it begins.
    driver.state.set(Resource::Pending);
    let future = (driver.run.borrow())();
    *driver.future.borrow_mut() = Some(future);
    driver.pending.set(true);
    poll(driver);
}

/// Polls once, publishing the outcome.
///
/// The future is taken out of the cell before it is polled: a poll runs user code, which may start
/// another run (a `restart` from inside the work), and a `RefCell` borrow held across that is a
/// panic rather than a surprise.
fn poll<T: Clone + 'static, E: Clone + 'static>(driver: &Driver<T, E>) {
    let Some(mut future) = driver.future.borrow_mut().take() else {
        driver.pending.set(false);
        return;
    };
    // A no-op waker, from std: a pending future is re-polled next frame, so a wake would only
    // repeat what the frame loop already does.
    let mut context = Context::from_waker(Waker::noop());
    // Archive into the effect instead of replacing it: a read after an `await` must keep the
    // dependencies the earlier polls found, or the branch it left would stop restarting the work.
    let depth = driver.effect.get().map(|id| {
        driver
            .runtime
            .borrow()
            .push_observer_accumulating(Observer::Effect(id))
    });

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        future.as_mut().poll(&mut context)
    }));

    if let Some(depth) = depth {
        driver.runtime.borrow().truncate_observer_stack(depth);
    }

    match outcome {
        Ok(Poll::Ready(Ok(value))) => {
            driver.pending.set(false);
            driver.state.set(Resource::Ready(value));
        }
        Ok(Poll::Ready(Err(error))) => {
            driver.pending.set(false);
            driver.state.set(Resource::Failed(error));
        }
        Ok(Poll::Pending) => *driver.future.borrow_mut() = Some(future),
        Err(payload) => {
            driver.pending.set(false);
            driver.state.set(Resource::Broken(panic_reason(payload)));
        }
    }
}

/// The continuation: one poll per frame while a run is in flight.
struct DriverTicker<T: 'static, E: 'static> {
    driver: Rc<Driver<T, E>>,
}

impl<T: Clone + 'static, E: Clone + 'static> Ticker for DriverTicker<T, E> {
    fn advance(&mut self, _dt: f32) -> bool {
        if self.driver.pending.get() {
            poll(&self.driver);
        }
        true
    }

    fn is_active(&self) -> bool {
        // Own state only: this is asked while the runtime is borrowed.
        self.driver.pending.get()
    }

    fn trace_name(&self) -> &'static str {
        "resource"
    }
}

fn panic_reason(payload: Box<dyn std::any::Any>) -> String {
    let text = payload
        .downcast_ref::<&'static str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the future panicked".to_string());
    format!("the future panicked: {text}")
}
