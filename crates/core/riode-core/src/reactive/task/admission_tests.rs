// Responsibility: Probes for task admission — a refusal is parked and retried, never run on the calling thread.

use super::*;
use super::super::ambient_guard;
use super::super::signal::Signal;
use super::pool::REFUSE_ALL;
use std::cell::Cell;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Refuses pool admission for as long as it lives, on this thread only.
///
/// A guard rather than a pair of stores: a panicking assertion would otherwise leave the refusal in
/// place for every later test on the thread — and the flag is per-thread precisely so it cannot
/// reach another one.
struct RefuseAll;

impl RefuseAll {
    fn new() -> Self {
        REFUSE_ALL.with(|flag| flag.set(true));
        Self
    }
}

impl Drop for RefuseAll {
    fn drop(&mut self) {
        REFUSE_ALL.with(|flag| flag.set(false));
    }
}

/// The execution boundary survives overload: a refused submission is parked, never run on the
/// thread that submitted it.
///
/// This is the shape that matters for the UI: a handler submits while every worker is busy. Running
/// the job there would freeze the frame and could deadlock a job that waits for the UI thread. The
/// refusal costs a frame of latency instead, and the result still arrives through the applier.
#[test]
fn a_submission_never_runs_the_work_on_the_calling_thread() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let ran = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&ran);

    let refusal = RefuseAll::new();
    let handle = spawn_task(
        move || {
            counter.fetch_add(1, Ordering::Relaxed);
            11u32
        },
        move |value| output.set(value),
    );
    drop(refusal);

    assert_eq!(
        ran.load(Ordering::Relaxed),
        0,
        "the submitting thread ran the work the pool refused"
    );
    assert_eq!(runtime.borrow().deferred_task_count(), 1, "it was not parked");
    assert!(
        runtime.borrow().has_pending_tasks(),
        "a parked task is still work the session owes"
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && output.get() == 0 {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(output.get(), 11, "the parked job never reached a worker");
    assert_eq!(runtime.borrow().deferred_task_count(), 0);
    assert!(!runtime.borrow().has_pending_tasks());
    assert!(!handle.is_cancelled());
}

/// A pool that never has room ends in a named refusal, not in a session that waits forever: the job
/// is given up on after its frame budget, its slot goes with it, and the app can go idle again.
#[test]
fn a_job_the_pool_never_admits_is_given_up_on_out_loud() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let ran = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&ran);

    let refusal = RefuseAll::new();
    let handle = spawn_task(
        move || {
            counter.fetch_add(1, Ordering::Relaxed);
            5u32
        },
        move |value| output.set(value),
    );

    // Frames keep coming (the slot is pending), and every one of them asks again.
    for _ in 0..super::DEFER_FRAMES {
        pump_tasks(&runtime);
    }
    assert_eq!(runtime.borrow().rejected_task_count(), 1);
    assert_eq!(runtime.borrow().deferred_task_count(), 0);
    assert!(
        !runtime.borrow().has_pending_tasks(),
        "a task given up on still holds the session awake"
    );
    drop(refusal);

    assert_eq!(output.get(), 0, "a task that never ran applied a value");
    assert_eq!(ran.load(Ordering::Relaxed), 0);
    assert_eq!(pump_tasks(&runtime), 0);
    handle.cancel();
}
