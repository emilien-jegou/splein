// Responsibility: Off-thread tasks whose results are applied on the UI thread.

#[path = "task/pool.rs"]
mod pool;

use super::ambient;
use super::runtime::ReactiveRuntime;
use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

/// Result envelope crossing the worker/main-thread boundary.
pub(crate) struct TaskResult {
    pub(crate) id: TaskId,
    pub(crate) value: Box<dyn Any + Send>,
}

/// Main-thread closure that consumes a task result and writes it into UI state.
pub(crate) type TaskApply = Box<dyn FnOnce(Box<dyn Any + Send>)>;

pub(crate) struct TaskControl {
    cancelled: AtomicBool,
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
            runtime.borrow_mut().task_appliers.remove(&self.id);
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
    let (id, sender, control) = {
        let mut rt = runtime.borrow_mut();
        let id = rt.alloc_task();
        let sender = rt.task_sender();
        let control = Arc::new(TaskControl::new());
        rt.task_appliers.insert(
            id,
            Box::new(move |value: Box<dyn Any + Send>| {
                if let Ok(value) = value.downcast::<T>() {
                    apply(*value);
                }
            }),
        );
        (id, sender, control)
    };

    let work_control = Arc::clone(&control);
    pool::submit(Box::new(move || {
        if work_control.is_cancelled() {
            return;
        }
        let value = work();
        if work_control.is_cancelled() {
            return;
        }
        drop(sender.send(TaskResult {
            id,
            value: Box::new(value),
        }));
    }));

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
    let runtime = ambient::current_runtime()
        .expect("spawn_task requires an ambient runtime; run inside an engine frame or guard");
    spawn_task_with(&runtime, work, apply)
}

/// Applies every completed task on the current thread, in completion order.
///
/// The caller must not hold a `ReactiveRuntime` borrow. Returns the number of
/// results applied.
pub fn pump_tasks(runtime: &Rc<RefCell<ReactiveRuntime>>) -> usize {
    let work = runtime.borrow_mut().take_ready_tasks();
    let count = work.len();
    for (apply, value) in work {
        apply(value);
    }
    count
}

impl ReactiveRuntime {
    pub(crate) fn alloc_task(&mut self) -> TaskId {
        let id = TaskId(self.next_task_id);
        self.next_task_id += 1;
        id
    }

    pub(crate) fn take_ready_tasks(&mut self) -> Vec<(TaskApply, Box<dyn Any + Send>)> {
        let mut work = Vec::new();
        while let Ok(result) = self.task_rx.try_recv() {
            if let Some(apply) = self.task_appliers.remove(&result.id) {
                work.push((apply, result.value));
            }
        }
        work
    }
}

#[cfg(test)]
#[path = "task/tests.rs"]
mod tests;
