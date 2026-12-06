// Responsibility: The pump lease's gates — clones share one registration, and the last one ends it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::ReactiveRuntime;

use super::*;
use crate::pump::count;

fn runtime() -> Runtime {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn clones_unregister_exactly_once() {
    let runtime = runtime();
    let lease = Subscription::new(&runtime, Rc::new(|| 0));
    let second = lease.clone();
    let third = lease.clone();
    assert_eq!(count(&runtime), 1, "one registration, three leases");
    assert_eq!(lease.leases(), 3);

    drop(second);
    drop(third);
    assert_eq!(count(&runtime), 1, "a dropped clone is not the end of the pump");

    drop(lease);
    assert_eq!(count(&runtime), 0, "the last lease ends the registration");
}

#[test]
fn a_lease_is_registered_when_it_is_built_and_drains_when_the_host_pumps() {
    let runtime = runtime();
    let lease = Subscription::new(&runtime, Rc::new(|| 7));
    assert_eq!(count(&runtime), 1);
    assert_eq!(crate::pump_all(&runtime), 7, "the leased pump is the one the host drains");
    drop(lease);
    assert_eq!(crate::pump_all(&runtime), 0);
}

#[test]
fn a_dropped_head_leaves_no_registration_behind() {
    // The shape every head has: build the pump inside a scope, hand the lease
    // back, and let the caller's copy go. Nothing in the scope unregisters.
    let runtime = runtime();
    let lease = {
        let inner = Subscription::new(&runtime, Rc::new(|| 0));
        inner
    };
    assert_eq!(count(&runtime), 1);
    drop(lease);
    assert_eq!(count(&runtime), 0);
}
