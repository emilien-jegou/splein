// Responsibility: Probes for `use_memo` — one derivation per instance, re-armed by a rebuild.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::batch::batch;
use super::effect::Effect;
use super::hooks::Cx;
use super::memo::use_memo;
use super::signal::Signal;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// One component body, run twice, the second time with a different capture.
///
/// The point is the pair: a memo is a *hook*, so the value a rebuild hands out is the instance's
/// derivation, not a new one built from scratch.
#[test]
fn a_rebuild_re_derives_from_this_builds_captures() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 3_i32);

    let first = cx.enter_named("Panel", || use_memo(move || count.get() * 2));
    assert_eq!(first.get(), 6);
    // A rebuild reads the same signal through a *new* closure with a different capture.
    let second = cx.enter_named("Panel", || use_memo(move || count.get() * 10));

    assert_eq!(second.get(), 30);
    assert_eq!(
        first.id(),
        second.id(),
        "the rebuild must recall the instance's derivation, not allocate another"
    );
    // One derivation, two handles: the first handle names the instance's memo, so it reads the
    // value the instance now derives. A memo is a value of the instance, not of the build.
    assert_eq!(first.get(), 30);
    assert_eq!(runtime.borrow().census().computed, 1);
}

#[test]
fn a_rebuild_re_subscribes_to_what_the_new_closure_reads() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let price = Signal::new(Rc::clone(&runtime), 10_i32);
    let quantity = Signal::new(Rc::clone(&runtime), 4_i32);

    let memo = cx.enter_named("Line", || use_memo(move || price.get()));
    // Rebuild over the other signal: what the previous closure read is no longer a dependency.
    let memo = cx.enter_named("Line", || use_memo(move || quantity.get()));

    assert_eq!(memo.get(), 4);
    quantity.set(7);
    assert_eq!(memo.get(), 7);

    // A write to the abandoned source must not even mark the derivation dirty.
    price.set(99);
    assert!(
        !runtime.borrow().computed_dirty.contains(&memo.id()),
        "the memo stayed subscribed to a signal its replaced closure no longer reads"
    );
}

#[test]
fn an_unrelated_write_does_not_re_derive() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let counted = Signal::new(Rc::clone(&runtime), 1_i32);
    let unrelated = Signal::new(Rc::clone(&runtime), 0_i32);
    let evaluations = Rc::new(Cell::new(0));

    let runs = Rc::clone(&evaluations);
    let memo = cx.enter_named("Panel", || {
        use_memo(move || {
            runs.set(runs.get() + 1);
            counted.get() * 2
        })
    });
    assert_eq!(evaluations.get(), 1, "the initial evaluation is eager");
    assert_eq!(memo.get(), 2);

    let memo = cx.enter_named("Panel", || use_memo(move || counted.get() * 2));
    assert_eq!(memo.get(), 2);
    // A rebuild re-arms the derivation; the next read derives once, not once per observer.
    assert_eq!(evaluations.get(), 1);

    unrelated.set(5);
    assert_eq!(memo.get(), 2);
    assert_eq!(evaluations.get(), 1, "an unrelated write re-derived the memo");
}

#[test]
fn two_instances_of_one_hook_hold_independent_values() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let left = Signal::new(Rc::clone(&runtime), 2_i32);
    let right = Signal::new(Rc::clone(&runtime), 5_i32);

    let a = cx.enter_keyed("a", || use_memo(move || left.get()));
    let b = cx.enter_keyed("b", || use_memo(move || right.get()));
    assert_eq!(a.get(), 2);
    assert_eq!(b.get(), 5);
    assert_ne!(a.id(), b.id());

    left.set(11);
    assert_eq!(a.get(), 11);
    assert_eq!(b.get(), 5);
}

#[test]
fn a_receiver_reads_the_new_value_after_a_rebuild_it_did_not_cause() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let source = Signal::new(Rc::clone(&runtime), 1_i32);
    let observed = Rc::new(Cell::new(0));

    let seen = Rc::clone(&observed);
    let first = cx.enter_named("Panel", || use_memo(move || source.get()));
    let receiver = first.map(move |value| {
        seen.set(value);
        value
    });
    assert_eq!(receiver.get(), 1);

    // The rebuild swaps the closure; the receiver must observe through the new one.
    let memo = cx.enter_named("Panel", || use_memo(move || source.get() * 100));
    assert_eq!(receiver.get(), 100);
    assert_eq!(observed.get(), 100);
    assert_eq!(memo.get(), 100);
}

#[test]
fn a_memo_has_no_equality_filter() {
    // The stated policy, and the reason `T: PartialEq` is not on the signature: a derivation
    // notifies when a *dependency* changes, not when its own value does. A receiver written as
    // "only if different" says so itself.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 1_i32);
    let runs = Rc::new(Cell::new(0));

    let positive = cx.enter_named("Panel", || use_memo(move || count.get() > 0));
    let seen = Rc::clone(&runs);
    let watched = positive.clone();
    let _effect = Effect::new(Rc::clone(&runtime), move || {
        let _ = watched.get();
        seen.set(seen.get() + 1);
    });
    assert_eq!(runs.get(), 1);

    // Still positive: the value is equal, the dependency moved.
    count.set(2);
    assert_eq!(positive.get(), true);
    assert_eq!(runs.get(), 2, "an unchanged value must still reach its receivers");
}

#[test]
fn a_memo_over_a_value_without_partial_eq_derives() {
    // No filter means no equality bound, so an application type that does not implement
    // `PartialEq` — a rendered list, a formatted paragraph — is a legal memo value.
    #[derive(Clone)]
    struct Roster {
        names: Vec<&'static str>,
    }

    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let count = Signal::new(Rc::clone(&runtime), 1_usize);

    let roster = cx.enter_named("Panel", || {
        use_memo(move || Roster {
            names: (0..count.get()).map(|_| "row").collect(),
        })
    });
    assert_eq!(roster.get().names.len(), 1);

    count.set(3);
    assert_eq!(roster.get().names.len(), 3);
}

#[test]
fn a_memo_read_inside_a_batch_sees_the_batched_value() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let left = Signal::new(Rc::clone(&runtime), 1_i32);
    let right = Signal::new(Rc::clone(&runtime), 2_i32);

    let sum = cx.enter_named("Panel", || use_memo(move || left.get() + right.get()));
    assert_eq!(sum.get(), 3);

    batch(&runtime, || {
        left.set(10);
        right.set(20);
    });
    assert_eq!(sum.get(), 30);
}
