// Responsibility: Probes for callable handles — `count()` is a tracked read, not a second meaning.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::hooks::Cx;
use super::memo::use_memo;
use super::prop::{IntoProp, Prop};
use super::signal::Signal;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn calling_a_signal_is_a_tracked_read() {
    // The one thing the shorthand must not become: a peek. A derivation built from `count()`
    // recomputes when `count` changes, exactly as one built from `count.get()` does.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 2_i32);

    let doubled = cx.enter(|| use_memo(move || count() * 2));
    assert_eq!(doubled(), 4);

    count.set(5);
    assert_eq!(doubled(), 10);
}

#[test]
fn a_memo_result_calls_like_a_signal() {
    // Two spellings, one meaning, and the same value whether the handle is written or derived.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 3_i32);

    let tripled = cx.enter(|| use_memo(move || count.get() * 3));
    assert_eq!(tripled(), 9);
    assert_eq!(tripled.get(), 9);

    count.set(4);
    assert_eq!(tripled(), 12);
}

#[test]
fn a_call_returns_an_owned_snapshot() {
    // `.get()` territory: the value read is a copy, so a later write does not reach back into what
    // the caller already holds. This is the difference between passing a value and passing a
    // handle, and calling keeps the value side of it.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let name = Signal::new(Rc::clone(&runtime), String::from("before"));

    let snapshot = name();
    name.set(String::from("after"));
    assert_eq!(snapshot, "before");
    assert_eq!(name(), "after");
}

#[test]
fn a_write_needs_no_mut_binding() {
    // `count` is never `mut`, and never cloned: the value is mutable, the binding is not.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let count = Signal::new(Rc::clone(&runtime), 1_i32);

    count.set(count() + 1);
    let bump = move || count.set(count() + 1);
    bump();
    bump();

    assert_eq!(count(), 4);
}

#[test]
fn a_callable_handle_is_still_a_live_prop() {
    // The conversion did not change hands: a handle reaches a `Prop` through the callable blanket,
    // and the prop is dynamic — it re-reads, so the leaf follows the value.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let name = Signal::new(Rc::clone(&runtime), String::from("first"));

    let prop: Prop<String> = name.into_prop();
    assert!(prop.is_dynamic());
    assert_eq!(prop.evaluate(), "first");

    name.set(String::from("second"));
    assert_eq!(prop.evaluate(), "second");
}

#[test]
fn a_closure_and_a_static_value_are_still_props() {
    // The three shapes a prop position accepts, side by side: a live handle, a producer closure
    // and a plain value. Adding the call syntax must not cost either of the other two.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let count = Signal::new(Rc::clone(&runtime), 1_i32);

    let produced: Prop<String> = (move || format!("{}", count())).into_prop();
    let literal: Prop<String> = String::from("fixed").into_prop();

    assert_eq!(produced.evaluate(), "1");
    count.set(7);
    assert_eq!(produced.evaluate(), "7");
    assert_eq!(literal.evaluate(), "fixed");
}

#[test]
fn a_counted_call_re_derives_once_per_read() {
    // Calling in a loop is not expensive by accident: a derivation still recomputes once and hands
    // out its cached value, so the shorthand cannot turn a read into work.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 2_i32);
    let evaluations = Rc::new(Cell::new(0));

    let runs = Rc::clone(&evaluations);
    let doubled = cx.enter(|| {
        use_memo(move || {
            runs.set(runs.get() + 1);
            count() * 2
        })
    });
    assert_eq!(doubled(), 4);
    assert_eq!(doubled(), 4);
    assert_eq!(doubled(), 4);
    assert_eq!(evaluations.get(), 1, "a memoized read repeated is one derivation");
}
