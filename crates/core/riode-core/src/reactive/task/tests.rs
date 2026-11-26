// Responsibility: Task pool result delivery and cancellation coverage.

use super::super::ambient_guard;
use super::super::readable::Readable;
use super::super::signal::Signal;
use super::*;
use std::time::{Duration, Instant};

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
