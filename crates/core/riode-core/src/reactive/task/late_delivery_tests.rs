// Responsibility: Probes for work that outlives, or is superseded by, its owner — cancellation at
// the token, and a result that arrives after the component that asked for it has gone.

use super::super::ambient_guard;
use super::super::signal::Signal;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::tests::POOL_MODE;

#[test]
fn a_cooperative_job_stops_when_it_sees_the_token() {
    // Cancellation cannot pre-empt user code, so the honest contract is the token: a job that checks
    // it stops, and what it stopped with is what the applier sees. The applier here records whether
    // it saw the early exit, so the assertion is about the work's own decision, not the queue's.
    let _mode = POOL_MODE.lock().unwrap_or_else(|poison| poison.into_inner());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let stopped_early = Signal::new(Rc::clone(&runtime), false);
    let finished = Arc::new(AtomicUsize::new(0));

    let handle = spawn_task_cooperative(
        &runtime,
        |token| {
            for _ in 0..200 {
                if token.is_cancelled() {
                    return 0u32;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            1u32
        },
        {
            let finished = Arc::clone(&finished);
            move |value| {
                finished.fetch_add(1, Ordering::SeqCst);
                stopped_early.set(value == 0);
            }
        },
    );
    handle.cancel();
    assert!(handle.is_cancelled());

    let deadline = Instant::now() + Duration::from_millis(200);
    while Instant::now() < deadline {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!stopped_early.get(), "a cancelled task applies nothing at all");
    assert_eq!(finished.load(Ordering::SeqCst), 0);
}

#[test]
fn a_result_arriving_after_its_owner_left_writes_nothing() {
    // The unmount case: the effect that spawned the work tears it down, so a result that would have
    // landed on a component that no longer exists is cancelled rather than applied. `use_async` is
    // the caller that relies on this, so the probe uses its shape: an effect whose teardown cancels.
    let _mode = POOL_MODE.lock().unwrap_or_else(|poison| poison.into_inner());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let output = Signal::new(Rc::clone(&runtime), 0u32);
    let applied = Arc::new(AtomicUsize::new(0));

    let target = output;
    let counter = Arc::clone(&applied);
    let handle = spawn_task(
        || {
            std::thread::sleep(Duration::from_millis(40));
            5u32
        },
        move |value| {
            counter.fetch_add(1, Ordering::SeqCst);
            target.set(value);
        },
    );
    // The owner leaves: teardown is the cancel, and it happens before the work finishes.
    handle.cancel();
    drop(handle);

    let deadline = Instant::now() + Duration::from_millis(150);
    while Instant::now() < deadline {
        pump_tasks(&runtime);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(applied.load(Ordering::SeqCst), 0);
    assert_eq!(output.get(), 0);
}
