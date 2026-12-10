// Responsibility: Probes for effect-cycle policy — a cycle damps at a budget with a diagnostic instead of recursing.
//
// Effect dispatch is synchronous: a write notifies the effects that read the signal and runs them
// before it returns. That is what keeps a frame's cascade in one pass, and it is also what used to
// turn a cycle into unbounded recursion — the scheduler's drain budget is a different path and never
// saw it. These probes pin the three outcomes that matter: a self-cycle, a two-effect cycle, and the
// ordinary cascade that must still behave.

use super::ambient_guard;
use super::runtime::ReactiveRuntime;
use super::signal::Signal;
use super::Effect;
use std::cell::Cell;
use std::rc::Rc;

/// A signal written by the effect that reads it.
///
/// Before the dispatch queue this recursed on the call stack until the process died, or failed on a
/// re-entrant `EffectCell` borrow. Now the rewrite queues itself and the budget ends it, with the
/// effect that would not settle named.
#[test]
fn a_self_cycle_settles_at_the_budget_instead_of_recursing() {
    let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let value = Signal::new(Rc::clone(&runtime), 0u32);

    let _effect = Effect::new(Rc::clone(&runtime), move || {
        let current = value.get();
        value.set(current + 1);
    });

    let settled = value.get();
    assert_eq!(
        runtime.borrow().stalled_settles(),
        1,
        "the cycle did not reach the dispatch budget, so it is not damped by it"
    );
    assert!(
        settled > 0 && settled < 100_000,
        "a damped cycle left {settled} writes behind, which is neither bounded nor running"
    );
}

/// Two effects that write each other's inputs: the same budget, the same diagnostic.
#[test]
fn a_two_effect_cycle_also_settles() {
    let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let first = Signal::new(Rc::clone(&runtime), 0u32);
    let second = Signal::new(Rc::clone(&runtime), 0u32);

    let _writes_second = Effect::new(Rc::clone(&runtime), move || {
        let read = first.get();
        second.set(read + 1);
    });
    let _writes_first = Effect::new(Rc::clone(&runtime), move || {
        let read = second.get();
        first.set(read + 1);
    });

    assert!(
        runtime.borrow().stalled_settles() >= 1,
        "two effects writing each other's inputs settled without the budget, which means it \
         terminated by accident rather than by policy"
    );
    assert!(first.get() < 100_000 && second.get() < 100_000);
}

/// The ordinary cascade must be untouched: one write, one effect, no cycle reported.
#[test]
fn an_ordinary_cascade_still_settles_in_one_pass() {
    let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 0u32);
    let derived = Signal::new(Rc::clone(&runtime), 0u32);
    let seen = Rc::new(Cell::new(0u32));

    // An effect that reacts by writing another signal: the chain a component's derived state makes.
    let _chain = Effect::new(Rc::clone(&runtime), {
        let derived = derived;
        move || derived.set(source.get() * 2)
    });
    let _reader = Effect::new(Rc::clone(&runtime), {
        let seen = Rc::clone(&seen);
        move || seen.set(derived.get())
    });

    source.set(21);
    assert_eq!(seen.get(), 42, "the chain did not carry the write through");
    assert_eq!(
        runtime.borrow().stalled_settles(),
        0,
        "an ordinary cascade was mistaken for a cycle"
    );
}
