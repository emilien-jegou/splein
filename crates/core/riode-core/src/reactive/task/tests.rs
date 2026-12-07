// Responsibility: Task pool result delivery and cancellation coverage.

use super::super::ambient_guard;
use super::super::signal::Signal;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::pool::{submit as submit_job, QUEUE_CAP};

#[test]
fn result_is_applied_on_the_pumping_thread() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let handle = spawn_task(
        move || {
            std::thread::sleep(Duration::from_millis(5));
            (42u32, std::thread::current().id())
        },
        move |(value, worker_thread)| {
            assert_ne!(worker_thread, std::thread::current().id());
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
#[test]
fn results_apply_in_production_order() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let order = Rc::new(RefCell::new(Vec::<u32>::new()));

    let slow_order = Rc::clone(&order);
    spawn_task(
        || {
            std::thread::sleep(Duration::from_millis(40));
            1u32
        },
        move |value| slow_order.borrow_mut().push(value),
    );
    let fast_order = Rc::clone(&order);
    spawn_task(
        || 2u32,
        move |value| fast_order.borrow_mut().push(value),
    );

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && order.borrow().len() < 2 {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(*order.borrow(), vec![2, 1]);
}
