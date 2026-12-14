// Responsibility: Probes for `use_callback` — one handle shared by many children, replaced by each
// rebuild, stable inside a call, and still an ordinary `Handler`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::callback::use_callback;
use super::hooks::Cx;
use super::signal::Signal;
use super::imports::{Callback, Propagation};
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn one_callback_reaches_two_children() {
    // The declaration an app wants: one operation, two children, no hand-written clone and no `mut`
    // binding anywhere.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 0_i32);

    let (first, second) = cx.enter_named("Panel", || {
        let reset = use_callback(move |_: &()| count.set(0));
        (reset.clone(), reset)
    });

    count.set(5);
    assert_eq!(first.invoke(&()), Propagation::Bubble);
    assert_eq!(count.get(), 0);
    count.set(9);
    second.invoke(&());
    assert_eq!(count.get(), 0);
}

#[test]
fn a_rebuild_replaces_what_a_retained_child_calls() {
    // The stale-capture bug this hook exists for: the child keeps build one's handle, and the
    // parent rebuilds with a closure over a different capture.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let left = Signal::new(Rc::clone(&runtime), 0_i32);
    let right = Signal::new(Rc::clone(&runtime), 0_i32);

    let child = cx.enter_named("Panel", || use_callback(move |_: &()| left.set(left.get() + 1)));
    let _rebuilt =
        cx.enter_named("Panel", || use_callback(move |_: &()| right.set(right.get() + 1)));

    child.invoke(&());
    assert_eq!(left.get(), 0, "the retained handle must not call an obsolete capture");
    assert_eq!(right.get(), 1);
}

#[test]
fn a_call_in_flight_finishes_with_the_closure_it_started_with() {
    // Replacement during a call: the body is cloned out of the cell before it runs, so a rebuild
    // triggered from inside a handler cannot swap the handler that is running.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let outer = Rc::new(Cell::new(0));
    let inner = Rc::new(Cell::new(0));

    let rebuild_cx = cx.clone();
    let during = Rc::clone(&inner);
    let counter = Rc::clone(&outer);
    let handler = cx.enter_named("Panel", move || {
        use_callback(move |_: &()| {
            // Mid-call: rebuild the same instance over a closure that writes the other counter.
            let swapped = Rc::clone(&during);
            rebuild_cx.enter_named("Panel", move || {
                use_callback(move |_: &()| swapped.set(swapped.get() + 1))
            });
            counter.set(counter.get() + 1);
        })
    });

    handler.invoke(&());
    assert_eq!(outer.get(), 1, "the running closure finished its own work");
    assert_eq!(inner.get(), 0, "the replacement did not take over the call in flight");

    // The next call is the replacement's.
    handler.invoke(&());
    assert_eq!(inner.get(), 1);
    assert_eq!(outer.get(), 1);
}

#[test]
fn a_callback_keeps_the_propagation_contract() {
    // Returning `Stop` stops the walk; returning nothing bubbles. Same answer as `Handler::new`, so
    // `on:` slots and namespace forwarding cannot tell the two apart.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let (stops, bubbles) = cx.enter_named("Panel", || {
        let stops = use_callback(|_: &()| Propagation::Stop);
        let bubbles = use_callback(|_: &()| ());
        (stops, bubbles)
    });

    assert_eq!(stops.invoke(&()), Propagation::Stop);
    assert_eq!(bubbles.invoke(&()), Propagation::Bubble);
}

#[test]
fn a_callback_forwards_through_the_absence_folding_type() {
    // The namespace record a component takes whole stores `Callback<T>`, and a `Handler` is one.
    // The hook must not be a new kind of value that cannot be forwarded.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let hits = Rc::new(Cell::new(0));
    let counted = Rc::clone(&hits);

    let handler = cx.enter_named("Panel", move || {
        use_callback(move |_: &()| counted.set(counted.get() + 1))
    });
    let forwarded: Callback<()> = handler.into();

    assert!(forwarded.is_some());
    assert_eq!(forwarded.invoke(&()), Propagation::Bubble);
    assert_eq!(hits.get(), 1);
}
