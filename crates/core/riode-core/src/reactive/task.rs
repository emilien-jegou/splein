// Responsibility: Off-thread tasks whose results are applied on the UI thread.

#[path = "task/deferred.rs"]
mod deferred;
#[path = "task/pool.rs"]
mod pool;

pub(crate) use deferred::DeferredJobs;
// Only the admission probe reads the window: the frame loop asks the queue, not the constant.
#[cfg(test)]
pub(crate) use deferred::DEFER_FRAMES;

use super::ambient;
use super::runtime::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

/// State published by [`crate::reactive::hooks::use_async`].
#[derive(Clone, Debug, PartialEq)]
pub enum AsyncValue<T> {
    Loading,
    Ready(T),
    Failed(String),
}

/// Identity of one spawned task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskId(pub(crate) u64);

/// A completion stamp meaning "this worker has not produced anything yet".
const UNSENT: u64 = 0;

/// A task's result slot: the typed channel its worker sends on, and the closure
/// that consumes whatever arrives.
///
/// Both are created together in [`spawn_task_with`], from a single `T`, so the
/// value the worker produces and the argument the applier takes cannot disagree.
/// The version this replaces erased the value into a `Box<dyn Any + Send>` and
/// downcast it when the applier ran: a mismatch there dropped the value on the
/// floor, leaving the hook's state pending forever with nothing in the log. The
/// fix is not a louder check — it is removing the erased value, so there is no
/// disagreement to detect. A wrong-type handoff is not expressible.
pub(crate) struct Slot<T> {
    rx: mpsc::Receiver<T>,
    apply: Option<Box<dyn FnOnce(T)>>,
    stamp: Arc<AtomicU64>,
}

/// What one drain of a [`TaskSlot`] found.
pub(crate) enum Progress {
    /// The worker produced a value: the thunk applies it, and the slot is spent.
    Ready(Box<dyn FnOnce()>),
    /// Nothing yet; the slot stays registered.
    Waiting,
    /// The worker is gone without having produced anything — cancelled or
    /// panicked — so waiting longer would leave a slot nobody reclaims.
    Spent,
}

/// What `pump_tasks` needs to know about an in-flight task, without knowing its
/// result type.
pub(crate) trait TaskSlot {
    /// Takes the produced value if there is one, as a thunk that applies it.
    ///
    /// Returned rather than applied so the caller can run it with no runtime
    /// borrow held: appliers write signals, which borrow the runtime again.
    fn progress(&mut self) -> Progress;

    /// When the worker produced its value, or [`UNSENT`] while it is still
    /// working. Stamped by the worker, so it orders *production*, not spawning.
    fn stamp(&self) -> u64;
}

impl<T: 'static> TaskSlot for Slot<T> {
    fn progress(&mut self) -> Progress {
        match self.rx.try_recv() {
            Ok(value) => match self.apply.take() {
                Some(apply) => Progress::Ready(Box::new(move || apply(value))),
                // Unreachable: a slot is spent by the same call that takes its
                // applier, and is dropped right after.
                None => Progress::Spent,
            },
            Err(mpsc::TryRecvError::Empty) => Progress::Waiting,
            Err(mpsc::TryRecvError::Disconnected) => Progress::Spent,
        }
    }

    fn stamp(&self) -> u64 {
        self.stamp.load(Ordering::Acquire)
    }
}

pub(crate) struct TaskControl {
    cancelled: AtomicBool,
}

/// A running task's view of its own cancellation.
///
/// The explicit half of the protocol: cancelling a task that has *not* started prevents it, but a
/// task already inside `work` cannot be interrupted from outside — pre-empting user code is not
/// something a thread can do safely. So the closure is given the flag and decides where it is safe
/// to stop, which is the only cooperative form that does not lie about what happened.
///
/// Cheap to clone and to poll: an atomic load, safe to check in a loop.
#[derive(Clone)]
pub struct TaskToken {
    control: Arc<TaskControl>,
}

impl TaskToken {
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }
}

impl TaskControl {
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// Handle to a spawned task. Cancellation is explicit; dropping the handle does
/// not cancel, so fire-and-forget callers can let it run to completion.
pub struct TaskHandle {
    id: TaskId,
    runtime: Weak<RefCell<ReactiveRuntime>>,
    control: Arc<TaskControl>,
}

impl TaskHandle {
    /// Cancels the task. A result already queued for the main thread is dropped.
    pub fn cancel(&self) {
        self.control.cancelled.store(true, Ordering::Release);
        if let Some(runtime) = self.runtime.upgrade() {
            runtime.borrow_mut().task_slots.remove(&self.id);
        }
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }

    #[must_use]
    pub fn id(&self) -> TaskId {
        self.id
    }
}

/// Spawns `work` on a worker thread and applies its result on the UI thread.
///
/// `work` must be `Send` and own its inputs; it must not touch signals or tree
/// state. `apply` runs on the thread that later calls [`pump_tasks`], normally
/// the UI thread at a frame seam, and receives the produced value there.
pub fn spawn_task_with<T, F, A>(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    work: F,
    apply: A,
) -> TaskHandle
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    A: FnOnce(T) + 'static,
{
    spawn_task_cooperative(runtime, move |_token| work(), apply)
}

/// [`spawn_task_with`] for work that wants to stop early when it is cancelled.
///
/// The token is the only way cancellation reaches a running job: `TaskHandle::cancel` sets the flag,
/// and a job that checks it can return whatever "I stopped" means to its applier. A job that never
/// checks it simply runs to completion, which is the behaviour every existing caller already has.
pub fn spawn_task_cooperative<T, F, A>(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    work: F,
    apply: A,
) -> TaskHandle
where
    T: Send + 'static,
    F: FnOnce(TaskToken) -> T + Send + 'static,
    A: FnOnce(T) + 'static,
{
    let (tx, rx) = mpsc::channel::<T>();
    let stamp = Arc::new(AtomicU64::new(UNSENT));
    let wake = runtime.borrow().wake_handle();
    let (id, clock, control) = {
        let mut rt = runtime.borrow_mut();
        let id = rt.alloc_task();
        let clock = Arc::clone(&rt.task_clock);
        let control = Arc::new(TaskControl::new());
        rt.task_slots.insert(
            id,
            Box::new(Slot {
                rx,
                apply: Some(Box::new(apply)),
                stamp: Arc::clone(&stamp),
            }),
        );
        (id, clock, control)
    };

    let work_control = Arc::clone(&control);
    let job: pool::Job = Box::new(move || {
        if work_control.is_cancelled() {
            return;
        }
        let token = TaskToken {
            control: Arc::clone(&work_control),
        };
        let value = work(token);
        // Stamped before the send and counted from one, so `UNSENT` stays a
        // value no completed worker can hold.
        stamp.store(clock.fetch_add(1, Ordering::AcqRel) + 1, Ordering::Release);
        drop(tx.send(value));
        // The frame that would apply this result does not exist yet, and no signal has been
        // written, so nothing the UI thread watches can ask for one. The wake is the only thing
        // that crosses back — and it only schedules, it never applies.
        if let Some(wake) = wake {
            wake();
        }
    });
    // A refusal is the session's to carry, not the caller's to execute: the pool never runs user
    // work on the submitting thread. Parking keeps the slot, so the app stays awake and the next
    // frame (or the wake, if the pool drains first) offers it again.
    if let Err(tagged) = pool::submit(job) {
        let parked = runtime.borrow_mut().defer_task(id, tagged);
        if !parked {
            reject(&mut runtime.borrow_mut(), id, "the deferred queue is full");
        }
    }

    TaskHandle {
        id,
        runtime: Rc::downgrade(runtime),
        control,
    }
}

/// Spawns work against the ambient runtime.
///
/// Intended for event handlers and effects. Panics when called outside an
/// engine-driven region, matching the rest of the ambient reactive API.
pub fn spawn_task<T, F, A>(work: F, apply: A) -> TaskHandle
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    A: FnOnce(T) + 'static,
{
    spawn_task_with(&ambient_runtime(), work, apply)
}

/// [`spawn_task_cooperative`] against the ambient runtime.
pub fn spawn_task_cooperative_here<T, F, A>(work: F, apply: A) -> TaskHandle
where
    T: Send + 'static,
    F: FnOnce(TaskToken) -> T + Send + 'static,
    A: FnOnce(T) + 'static,
{
    spawn_task_cooperative(&ambient_runtime(), work, apply)
}

fn ambient_runtime() -> Rc<RefCell<ReactiveRuntime>> {
    ambient::current_runtime()
        .expect("spawn_task requires an ambient runtime; run inside an engine frame or guard")
}

/// Drops a task the session will never run, and says so once per rejection.
///
/// Its slot goes with it: the applier can only ever consume a value nobody will send, and leaving
/// the slot registered would keep `has_pending_tasks` true forever, so the session would never go
/// idle again — a stuck task turning into a spinning app.
fn reject(runtime: &mut ReactiveRuntime, id: TaskId, why: &str) {
    runtime.task_slots.remove(&id);
    runtime.rejected_tasks = runtime.rejected_tasks.saturating_add(1);
    tracing::warn!(
        task = id.0,
        why,
        "riode: a task was never admitted to a worker and will not run"
    );
}

/// Applies every completed task on the current thread, in completion order.
///
/// The caller must not hold a `ReactiveRuntime` borrow. Returns the number of
/// results applied.
pub fn pump_tasks(runtime: &Rc<RefCell<ReactiveRuntime>>) -> usize {
    let rejected = runtime.borrow_mut().retry_deferred();
    for id in rejected {
        reject(&mut runtime.borrow_mut(), id, "no frame could admit it in time");
    }
    let mut ready = Vec::new();
    let mut waiting = Vec::new();
    for (id, mut slot) in runtime.borrow_mut().take_task_slots() {
        match slot.progress() {
            Progress::Ready(apply) => ready.push((slot.stamp(), apply)),
            Progress::Waiting => waiting.push((id, slot)),
            Progress::Spent => {}
        }
    }
    let applied = ready.len();
    ready.sort_by_key(|(stamp, _)| *stamp);
    // Restored *before* any applier runs. An applier is user code and may panic; unwinding out of
    // one used to skip this restore, so an unrelated unfinished task lost its receiver and its
    // applier — its result would arrive to nobody, forever. The waiting slots are independent of
    // the ready ones, so there is no reason for them to wait on user work at all.
    runtime.borrow_mut().restore_task_slots(waiting);
    // Appliers run with the borrow released: a `Signal::set` borrows again.
    for (_, apply) in ready {
        apply();
    }
    applied
}

impl ReactiveRuntime {
    /// Parks a job the pool refused, returning whether there was room for it.
    pub(crate) fn defer_task(&mut self, id: TaskId, job: pool::Deferred) -> bool {
        self.deferred.park(id, job)
    }

    /// Offers every parked job again, returning the tasks given up on.
    pub(crate) fn retry_deferred(&mut self) -> Vec<TaskId> {
        self.deferred.retry()
    }

    /// Jobs waiting for pool admission. Diagnostics and probes.
    #[must_use]
    pub fn deferred_task_count(&self) -> usize {
        self.deferred.len()
    }

    /// Tasks the session gave up on because the pool never had room.
    #[must_use]
    pub fn rejected_task_count(&self) -> u64 {
        self.rejected_tasks
    }

    pub(crate) fn alloc_task(&mut self) -> TaskId {
        let id = TaskId(self.next_task_id);
        self.next_task_id += 1;
        id
    }

    pub(crate) fn take_task_slots(&mut self) -> Vec<(TaskId, Box<dyn TaskSlot>)> {
        self.task_slots.drain().collect()
    }

    pub(crate) fn restore_task_slots(&mut self, waiting: Vec<(TaskId, Box<dyn TaskSlot>)>) {
        self.task_slots.extend(waiting);
    }
}

#[cfg(test)]
#[path = "task/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "task/admission_tests.rs"]
mod admission_tests;

#[cfg(test)]
#[path = "task/late_delivery_tests.rs"]
mod late_delivery_tests;
