// Responsibility: Proof that a mutation's supersession is a ticket — a reset retires the run in
// flight, so its outcome has nowhere to land and the next run starts clean.

// The unit tests in `src` cover the builder's shape. These drive what a caller
// does: start a write whose body is still out, retire it, and check that nothing
// it says afterwards reaches the state it was retired from.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, Cancel, HookError, Runtime};
use riode_toolkit_query::{use_mutation, MutationState};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// A gate the test opens: the body blocks until it does, which keeps the run in
/// flight for as long as the assertions need.
#[derive(Clone)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn shut() -> Self {
        Self(Arc::new((Mutex::new(false), Condvar::new())))
    }

    /// Blocks the calling thread until the test opens the gate.
    fn wait(&self) {
        let (lock, opened) = &*self.0;
        let mut open = lock.lock().expect("the gate's lock");
        while !*open {
            open = opened.wait(open).expect("the gate's lock");
        }
    }

    fn open(&self) {
        let (lock, opened) = &*self.0;
        *lock.lock().expect("the gate's lock") = true;
        opened.notify_all();
    }
}

/// A frame seam: the bridges and the task queue, a fixed number of times.
fn pump_for(runtime: &Runtime, frames: usize) {
    for _ in 0..frames {
        pump_all(runtime);
        pump_tasks(runtime);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_reset_voids_the_run_already_in_flight() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let gate = Gate::shut();
    let waited = gate.clone();

    let save = cx.enter_keyed("editor", || {
        use_mutation().run(move |_input: u32, _cancel: &Cancel| {
            waited.wait();
            Ok::<u32, HookError>(7)
        })
    });

    save.run(1);
    assert!(save.is_pending(), "the write is out");

    save.reset();
    assert_eq!(save.state().get(), MutationState::Idle, "reset reports idle");

    // The body finishes now, exactly as a blocking request would.
    gate.open();
    pump_for(&runtime, 40);
    assert_eq!(
        save.state().get(),
        MutationState::Idle,
        "the retired run's outcome has nowhere to land"
    );

    // And the reset left no orphan: the next write runs and publishes.
    save.run(2);
    for _ in 0..400 {
        pump_for(&runtime, 1);
        if save.state().get() != MutationState::Pending {
            break;
        }
    }
    assert_eq!(
        save.state().get(),
        MutationState::Success(7),
        "a reset run is followed by a run that can publish"
    );
}

/// A cancel retires the run the same way — the ticket is the one mechanism, so
/// the two commands cannot drift.
#[test]
fn a_cancel_voids_the_run_already_in_flight() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let gate = Gate::shut();
    let waited = gate.clone();

    let save = cx.enter_keyed("editor", || {
        use_mutation().run(move |_input: u32, _cancel: &Cancel| {
            waited.wait();
            Ok::<u32, HookError>(9)
        })
    });

    save.run(1);
    save.cancel();
    assert_eq!(save.state().get(), MutationState::Idle);
    gate.open();
    pump_for(&runtime, 40);
    assert_eq!(save.state().get(), MutationState::Idle);
}
