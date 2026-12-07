// Responsibility: The ambient-resolution contract — one engine per thread, and every violation named.

use super::*;

use super::super::runtime::ReactiveRuntime;
use super::super::signal::Signal;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// The panic message a `catch_unwind` caught, so a test can assert *which*
/// failure fired instead of only that something did.
fn message(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| (*text).to_string()))
        .unwrap_or_else(|| "<non-string panic>".to_string())
}

#[test]
fn a_handle_used_under_another_engine_names_both_epochs() {
    let first = runtime();
    let signal = Signal::new(Rc::clone(&first), 1u32);
    let second = runtime();

    let caught = catch_unwind(AssertUnwindSafe(|| {
        let _ambient = guard(&second);
        let _ = signal.get();
    }))
    .expect_err("a handle must not resolve under a foreign engine");

    let text = message(caught);
    assert!(text.contains("wrong engine"), "{text}");
    assert!(
        text.contains("signals cannot cross engines"),
        "the panic states the rule, not just the mismatch: {text}"
    );
}

#[test]
fn a_handle_outliving_its_engine_names_the_drop() {
    let engine = runtime();
    let signal = Signal::new(Rc::clone(&engine), 1u32);
    drop(engine);

    let caught = catch_unwind(AssertUnwindSafe(|| {
        let _ = signal.get();
    }))
    .expect_err("a Copy handle does not keep its engine alive");

    assert!(
        message(caught).contains("after its runtime was dropped"),
        "the panic says the engine is gone, not that a lookup failed"
    );
}

#[test]
fn popping_a_guard_restores_the_engine_that_was_outer() {
    let outer = runtime();
    let inner = runtime();
    let outer_signal = Signal::new(Rc::clone(&outer), 7u32);
    let _outer_ambient = guard(&outer);

    {
        let _inner_ambient = guard(&inner);
        assert_eq!(
            current_runtime().map(|rt| rt.borrow().epoch),
            Some(inner.borrow().epoch),
            "the innermost region is the ambient one"
        );
    }

    assert_eq!(
        outer_signal.get(),
        7,
        "leaving a nested region puts the outer engine back"
    );
}

/// A region that empties the stack leaves its own engine recorded. That is what
/// lets code *between* frames read the signals it just built — `Engine` drives in
/// short guards, so the alternative would be a handle that only works inside one.
#[test]
fn an_emptied_stack_keeps_the_engine_it_drove() {
    let engine = runtime();
    let signal = Signal::new(Rc::clone(&engine), 3u32);

    drop(guard(&engine));

    assert_eq!(signal.get(), 3);
}

#[test]
fn a_handle_read_with_no_runtime_at_all_names_the_remedy() {
    let caught = catch_unwind(AssertUnwindSafe(|| {
        let _ = resolve(0);
    }))
    .expect_err("resolution with nothing recorded cannot succeed");

    assert!(
        message(caught).contains("no ambient runtime"),
        "the panic tells the caller how to make one ambient"
    );
}
