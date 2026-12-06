// Responsibility: The one door to a background job — a bounded worker pool, per runtime.

// A toolklt daemon that answers a command with `thread::spawn` grows one OS
// thread per call: no queue, no cap, no cancellation, no handle. This is the
// type that replaces it, and the slot below is what makes it installable — a
// test gates a worker and submits the same way a daemon does.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::shared::{Runtime, Shared};

/// One unit of work.
type Job = Box<dyn FnOnce() + Send>;

/// Why a submission failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExecutorError {
    /// The executor was closed; the job was refused, not dropped silently.
    #[error("executor closed")]
    Closed,
    /// The bounded queue was full; the job was refused — which the reactive side
    /// can show, unlike a thread count nobody watches.
    #[error("queue full ({capacity} slots)")]
    Full {
        /// The queue capacity that was hit.
        capacity: usize,
    },
}

/// Shared state between the handle and its workers.
struct State {
    sender: Mutex<Option<SyncSender<Job>>>,
    pending: AtomicUsize,
    closed: AtomicBool,
}

impl State {
    /// Counts the job as submitted *before* enqueueing, so queued work is
    /// visible in `pending` and saturation is observable while a worker is still
    /// busy; a refused job is uncounted again.
    fn submit(&self, job: Job, capacity: usize) -> Result<(), ExecutorError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(ExecutorError::Closed);
        }
        self.pending.fetch_add(1, Ordering::SeqCst);
        let refused = {
            let sender = self.sender.lock();
            match sender.as_ref() {
                Some(sender) => match sender.try_send(job) {
                    Ok(()) => None,
                    Err(TrySendError::Full(_)) => Some(ExecutorError::Full { capacity }),
                    Err(TrySendError::Disconnected(_)) => Some(ExecutorError::Closed),
                },
                None => Some(ExecutorError::Closed),
            }
        };
        if refused.is_some() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
        refused.map_or(Ok(()), Err)
    }
}

/// A fixed-size pool of blocking workers with a bounded queue.
///
/// `pending()` counts submitted-but-unfinished jobs — queued work included,
/// because the counter is bumped on submit and decremented only after the job
/// (or its panic) completes.
pub struct Executor {
    state: Arc<State>,
    capacity: usize,
}

impl Executor {
    /// An executor with `workers` threads and a queue of `queue_cap` slots.
    ///
    /// `queue_cap` is normalised to at least one *before* the channel is built,
    /// and the normalised value is the one stored: `sync_channel(0)` is a
    /// rendezvous channel with no slots, so a `Full { capacity }` that reported
    /// any other number would be describing a queue that does not exist.
    pub fn new(workers: usize, queue_cap: usize) -> Self {
        let capacity = queue_cap.max(1);
        let (sender, receiver) = sync_channel::<Job>(capacity);
        let state = Arc::new(State {
            sender: Mutex::new(Some(sender)),
            pending: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
        });
        let receiver = Arc::new(Mutex::new(receiver));
        for _ in 0..workers.max(1) {
            let state = Arc::clone(&state);
            let receiver = Arc::clone(&receiver);
            std::thread::spawn(move || worker_loop(state, receiver));
        }
        Self { state, capacity }
    }

    /// Submits a job. `Err(Full)` when the queue is full, `Err(Closed)` after
    /// [`Executor::close`] — the job is refused, never dropped silently.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), ExecutorError> {
        self.state.submit(Box::new(job), self.capacity)
    }

    /// Submitted-but-unfinished jobs: queued or currently running.
    pub fn pending(&self) -> usize {
        self.state.pending.load(Ordering::SeqCst)
    }

    /// How many jobs the queue holds.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Stops accepting work; workers drain whatever was accepted.
    pub fn close(&self) {
        self.state.closed.store(true, Ordering::SeqCst);
        *self.state.sender.lock() = None;
    }
}

impl std::fmt::Debug for Executor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Executor")
            .field("capacity", &self.capacity)
            .field("pending", &self.pending())
            .finish()
    }
}

fn worker_loop(state: Arc<State>, receiver: Arc<Mutex<Receiver<Job>>>) {
    loop {
        let job = {
            let guard = receiver.lock();
            guard.recv()
        };
        match job {
            Ok(job) => {
                // A panicking job must not kill the worker or leak its count:
                // catch, account, continue.
                let panicked = catch_unwind(AssertUnwindSafe(job)).is_err();
                if panicked {
                    tracing::warn!(target: "riode::toolkit", "job panicked; worker continues");
                }
                state.pending.fetch_sub(1, Ordering::SeqCst);
            }
            Err(_) => return,
        }
    }
}

/// The executor for this runtime, installed on first use.
pub fn executor_of(runtime: &Runtime) -> Shared<ExecutorSlot> {
    Shared::with(runtime, ExecutorSlot::default)
}

/// Replaces this runtime's executor.
///
/// Written *through* the slot, not into a new one, for the reason `set_spawner`
/// exists: a hook that already cloned the slot keeps reading it, so installing a
/// gated worker before mounting reaches the hook that mounts after.
pub fn set_executor(runtime: &Runtime, executor: Executor) -> Shared<ExecutorSlot> {
    let slot = executor_of(runtime);
    slot.install(executor);
    slot
}

/// The indirection that lets one runtime hold any executor.
#[derive(Clone)]
pub struct ExecutorSlot {
    executor: std::rc::Rc<std::cell::RefCell<std::rc::Rc<Executor>>>,
}

impl ExecutorSlot {
    /// Wraps an executor.
    pub fn new(executor: Executor) -> Self {
        Self {
            executor: std::rc::Rc::new(std::cell::RefCell::new(std::rc::Rc::new(executor))),
        }
    }

    /// Swaps the executor every clone of this slot reads.
    pub fn install(&self, executor: Executor) {
        *self.executor.borrow_mut() = std::rc::Rc::new(executor);
    }

    /// Submits a job to the installed executor.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), ExecutorError> {
        self.executor.borrow().submit(job)
    }

    /// The installed executor, for `pending()` and `close()`.
    pub fn handle(&self) -> std::rc::Rc<Executor> {
        std::rc::Rc::clone(&self.executor.borrow())
    }
}

impl Default for ExecutorSlot {
    fn default() -> Self {
        // Two workers and a short queue: a toolkit daemon answers one-shots on a
        // blocking bus, and a deep queue behind it would only delay the refusal
        // that the caller can act on.
        Self::new(Executor::new(2, 8))
    }
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;
