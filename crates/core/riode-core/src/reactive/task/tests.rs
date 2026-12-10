// Responsibility: Task pool result delivery and cancellation coverage.

use super::super::ambient_guard;
use super::super::signal::Signal;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::pool::{submit as submit_job, FORCE_INLINE, QUEUE_CAP};

/// The forced-inline hook is process-global, so the tests that care which
/// thread ran a job take this lock.
static POOL_MODE: Mutex<()> = Mutex::new(());

/// The work may run on a pool worker *or* inline on the submitter (the documented
/// fallback), but the result is applied on the pumping thread either way. That split
/// is the contract; asserting the work left this thread would be asserting the
/// pool's load.
#[test]
fn result_is_applied_on_the_pumping_thread() {
    let _mode = POOL_MODE.lock().unwrap_or_else(|poison| poison.into_inner());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let pumping = std::thread::current().id();
    let handle = spawn_task(
        move || {
            std::thread::sleep(Duration::from_millis(5));
            42u32
        },
        move |value| {
            assert_eq!(std::thread::current().id(), pumping);
            output.set(value);
        },
    );

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        pump_tasks(&runtime);
        if output.get() == 42 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(output.get(), 42);
    handle.cancel();
}

#[test]
fn cancelled_task_never_applies_its_result() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);

    let handle = spawn_task(
        || {
            std::thread::sleep(Duration::from_millis(30));
            7u32
        },
        move |value| output.set(value),
    );
    handle.cancel();
    assert!(handle.is_cancelled());

    let deadline = Instant::now() + Duration::from_millis(150);
    while Instant::now() < deadline {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(output.get(), 0, "cancelled result must be discarded");
}

#[test]
fn cancellation_after_completion_is_harmless() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);

    let handle = spawn_task(|| 9u32, move |value| output.set(value));
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        pump_tasks(&runtime);
        if output.get() == 9 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    handle.cancel();
    assert_eq!(output.get(), 9);
}

/// More submissions than the queue can hold still run every one of them: the
/// bound is backpressure, not loss.
#[test]
fn a_burst_past_the_queue_cap_runs_every_job() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let ran = Arc::new(AtomicUsize::new(0));

    // Three times the cap, each job holding the queue long enough that the
    // submitter has to take some of them inline.
    for _ in 0..(QUEUE_CAP * 3) {
        let ran = Arc::clone(&ran);
        submit_job(Box::new(move || {
            std::thread::sleep(Duration::from_micros(200));
            ran.fetch_add(1, Ordering::Relaxed);
        }));
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && ran.load(Ordering::Relaxed) < QUEUE_CAP * 3 {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        ran.load(Ordering::Relaxed),
        QUEUE_CAP * 3,
        "every submitted job runs, whether it was queued or taken inline"
    );
}

/// A worker that never produces a value must not leave its slot registered: the
/// slot is the only thing holding the applier, and the pump is the only thing
/// that reclaims it.
#[test]
fn a_slot_whose_worker_dies_is_reclaimed() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let applied = Rc::new(std::cell::Cell::new(0u32));
    let counter = Rc::clone(&applied);
    let (tx, rx) = mpsc::channel::<u32>();
    let id = {
        let mut rt = runtime.borrow_mut();
        let id = rt.alloc_task();
        rt.task_slots.insert(
            id,
            Box::new(Slot {
                rx,
                apply: Some(Box::new(move |_| counter.set(counter.get() + 1))),
                stamp: Arc::new(AtomicU64::new(UNSENT)),
            }),
        );
        id
    };

    drop(tx);

    assert_eq!(pump_tasks(&runtime), 0, "nothing was produced, so nothing applies");
    assert_eq!(runtime.borrow().task_slots.get(&id).is_none(), true);
    assert_eq!(applied.get(), 0);
}

/// Results apply in the order the workers produced them, not the order the
/// tasks were spawned.
///
/// Driven at the slot level: the shared pool decides when a job actually runs,
/// and under test load a job may be taken inline, so a test that spawned two
/// tasks and expected a production order would be asserting the scheduler's
/// mood. The stamps are what the pump sorts by, and they are the worker's, not
/// the spawn's.
#[test]
fn results_apply_in_production_order() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let order = Rc::new(RefCell::new(Vec::<u32>::new()));

    let slot = |value: u32, stamp: u64, order: &Rc<RefCell<Vec<u32>>>| {
        let (tx, rx) = mpsc::channel::<u32>();
        let recorder = Rc::clone(order);
        let apply: Box<dyn FnOnce(u32)> = Box::new(move |value| recorder.borrow_mut().push(value));
        tx.send(value).expect("the slot's own receiver is alive");
        drop(tx);
        Box::new(Slot {
            rx,
            apply: Some(apply),
            stamp: Arc::new(AtomicU64::new(stamp)),
        }) as Box<dyn TaskSlot>
    };

    {
        let mut rt = runtime.borrow_mut();
        let spawned_first = rt.alloc_task();
        let spawned_second = rt.alloc_task();
        // Spawned first, produced second.
        rt.task_slots.insert(spawned_first, slot(1, 2, &order));
        rt.task_slots.insert(spawned_second, slot(2, 1, &order));
    }

    assert_eq!(pump_tasks(&runtime), 2);
    assert_eq!(*order.borrow(), vec![2, 1]);
}

/// Submission may run the work on the thread that submitted it, and the result
/// still reaches its applier on the pumping thread.
///
/// The fallback is a documented contract, not an accident: when no worker can
/// start (or the queue is saturated), running inline is the choice that never
/// loses a task. A caller that assumes "a worker" is what breaks, so the shape
/// is pinned here.
#[test]
fn the_fallback_runs_the_work_on_the_submitting_thread() {
    let _mode = POOL_MODE.lock().unwrap_or_else(|poison| poison.into_inner());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let submitting = std::thread::current().id();

    FORCE_INLINE.store(true, Ordering::Relaxed);
    let handle = spawn_task(
        move || (11u32, std::thread::current().id()),
        move |(value, worker_thread)| {
            assert_eq!(
                worker_thread, submitting,
                "the fallback runs the job on the thread that submitted it"
            );
            output.set(value);
        },
    );
    FORCE_INLINE.store(false, Ordering::Relaxed);

    assert!(!handle.is_cancelled());
    // The work already ran, but the *result* still waits for the pump: the
    // fallback changes which thread does the work, never when it is applied.
    assert_eq!(pump_tasks(&runtime), 1);
    assert_eq!(output.get(), 11);
}

/// A finished task must be able to ask for the frame that applies it.
///
/// This is the loading-screen shape: the session is idle — no input, no animation, nothing dirty,
/// so `pump_tasks` is not called — the worker finishes, and without a wake the result sits in its
/// slot until something unrelated drives a frame. The wake schedules; it must not apply.
#[test]
fn a_completed_task_wakes_an_idle_session() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    runtime.borrow_mut().set_wake_handle(move || {
        counter.fetch_add(1, Ordering::Release);
    });
    let output = Signal::new(Rc::clone(&runtime), 0u32);

    let handle = spawn_task(move || 7u32, move |value| output.set(value));

    let deadline = Instant::now() + Duration::from_secs(2);
    while wakes.load(Ordering::Acquire) == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        wakes.load(Ordering::Acquire),
        1,
        "a completed task did not schedule its session"
    );
    assert_eq!(
        output.get(),
        0,
        "the wake applied the result instead of scheduling a frame"
    );

    assert_eq!(pump_tasks(&runtime), 1, "the frame it asked for applied nothing");
    assert_eq!(output.get(), 7);
    assert!(
        !runtime.borrow().has_pending_tasks(),
        "a spent slot is still registered, so the session never goes idle"
    );
    handle.cancel();
}

/// An application that installed no wake still must not sleep through its own work: a pending task
/// is a reason to keep the engine awake, not something only the event loop knows about.
#[test]
fn pending_work_keeps_the_engine_awake() {
    use crate::runtime::Engine;

    let mut engine = Engine::headless(200, 100);
    assert!(!engine.has_active_motion(), "a fresh engine is idle");
    let runtime = engine.runtime();

    let (release, blocked) = mpsc::channel::<()>();
    let handle = spawn_task_with(
        &runtime,
        move || {
            blocked.recv().ok();
            1u32
        },
        |_value| {},
    );
    assert!(
        engine.has_active_motion(),
        "a pending task left the engine reporting itself idle"
    );

    drop(release);
    let deadline = Instant::now() + Duration::from_secs(2);
    while engine.has_active_motion() && Instant::now() < deadline {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!engine.has_active_motion(), "the task's slot outlived its result");
    handle.cancel();
}
