// Responsibility: Proof that a query's gate is a subscription — a flag that opens arms the fetch
// with no rebuild, and a flag that never opens costs nothing.

// The gate used to be stored and read once in `call`, so a dependent query whose
// input appeared later sat stale forever with nobody to wake it. These drive the
// two directions a caller cares about.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::{use_signal, Cx};
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, HookError, Runtime};
use riode_toolkit_query::{use_query, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// A frame seam: the bridges and the task queue, until `done` or a deadline.
fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the fetch never settled");
}

/// A frame seam for a fixed number of frames — for the assertions that a fetch
/// did *not* happen, where `settle` would wait forever.
fn pump_for(runtime: &Runtime, frames: usize) {
    for _ in 0..frames {
        pump_all(runtime);
        pump_tasks(runtime);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_gate_that_turns_true_arms_the_fetch_without_a_rebuild() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));

    let (open, query) = cx.enter_keyed("gated-panel", || {
        let open = use_signal(false);
        let gate = open;
        let counter = Arc::clone(&calls);
        let query = use_query("lazy.read")
            .fetch(move |_key, _cancel| {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok::<u32, HookError>(5)
            })
            .when(move || gate.get())
            .call();
        (open, query)
    });

    pump_for(&runtime, 20);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "a shut gate never fetches"
    );
    assert_eq!(query.data.get(), None);
    assert_eq!(query.status.get(), QueryStatus::Idle);

    // Opening the gate is a signal write and nothing else: no rebuild happens,
    // so the arming can only come from the effect over the gate's own reads.
    open.set(true);
    settle(&runtime, || query.status.get() == QueryStatus::Success);
    assert_eq!(query.data.get(), Some(5));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one opening, one fetch — not one per frame"
    );
}
