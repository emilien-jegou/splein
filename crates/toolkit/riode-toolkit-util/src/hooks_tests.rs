//! Tests for `use_async`: the work re-runs per rebuild, the body never
//! re-subscribes to the task state, and the landing stays single-path.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::task::AsyncValue;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, Runtime};

use crate::hooks::use_async;

/// A frame seam: the bridges and the task queue, until `done` or a deadline.
fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..10_000 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::yield_now();
    }
    panic!("the flight never settled");
}

fn harness() -> (Runtime, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

#[test]
fn the_work_re_runs_after_a_rebuild() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let flights = Arc::new(AtomicU32::new(0));

    let first = {
        let flights = Arc::clone(&flights);
        cx.enter_keyed("panel", move || {
            flights.fetch_add(1, Ordering::SeqCst);
            use_async(move || Ok(1u32))
        })
    };
    settle(&runtime, || first.data.get() == Some(1));

    // A rebuild is a navigation: the new body hands over fresh work, and it
    // must actually run — this is the one-shot-slot regression.
    let second = {
        let flights = Arc::clone(&flights);
        cx.enter_keyed("panel", move || {
            flights.fetch_add(1, Ordering::SeqCst);
            use_async(move || Ok(2u32))
        })
    };
    settle(&runtime, || second.data.get() == Some(2));

    assert_eq!(flights.load(Ordering::SeqCst), 2, "each rebuild ran the new work once");
}

#[test]
fn a_data_write_never_re_runs_the_owning_body() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let runs = Rc::new(Cell::new(0u32));

    let flight = {
        let runs = Rc::clone(&runs);
        cx.enter_keyed("panel", move || {
            runs.set(runs.get() + 1);
            use_async(move || Ok(1u32))
        })
    };
    settle(&runtime, || flight.data.get() == Some(1));
    assert_eq!(runs.get(), 1, "the body ran once to build the hook");

    // Write the task state from outside the body — exactly what the apply
    // step does when a flight lands. The sync effect must land it; the body
    // must stay subscribed to nothing.
    flight.state.set(AsyncValue::Ready(9u32));
    settle(&runtime, || flight.data.get() == Some(9));

    assert_eq!(flight.data.get(), Some(9));
    assert!(flight.updated_at.get().is_some());
    assert!(!flight.fetching.get());
    assert_eq!(runs.get(), 1, "the body did not re-run on the task write");
}

#[test]
fn landing_flips_fetching_off_through_the_sync_effect() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let flight = cx.enter_keyed("panel", move || use_async(move || Ok(1u32)));
    settle(&runtime, || !flight.fetching.get());

    assert_eq!(flight.state.get(), AsyncValue::Ready(1));
    assert_eq!(flight.data.get(), Some(1));
    assert!(flight.updated_at.get().is_some());
}
