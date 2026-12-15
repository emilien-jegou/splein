// Single responsibility: Proof that a scope's departure clock and its motion registrations survive
// exactly as long as they should — the two lifetimes that are not hook memory.

//! Hook state is one owner record; these are the two registrations a *live* component keeps that are
//! not hook state, and each has a different correct lifetime:
//!
//! - A leaver's departure clock must outlive its logical removal, because the run it drives is what
//!   keeps the box on screen. Disposing at the decision would leave it reading a dead signal.
//! - A FLIP cell's post-layout sample and keepalive ticker must *not* outlive the component, because
//!   they hold the cell, the cell holds an element handle, and the handle holds the runtime: keeping
//!   either one alive keeps the whole session alive and reclaims nothing.
//!
//! Both are asserted here rather than from the outside, because "the purge calls the disposer" is a
//! claim about code and "the count came back" / "the weak reference expired" are claims about state.

use super::super::anim::Spring;
use super::super::reactive::hooks::{use_signal, Cx};
use super::imports::*;
use super::unmount_disposal_tests::{boxed, container, mounted};
use super::{component_scope_named, Element, ElementRef};
use std::cell::RefCell;
use std::rc::Rc;

/// The departure case, which is where "dispose on unmount" can be wrong rather than merely late.
///
/// A component that declares `use_exit` keeps painting itself out of the clock it filed, so its
/// state must survive its *logical* removal: the disposal point is the purge that follows the run,
/// not the reconcile that decided the removal. Disposing at the decision would leave the leaver
/// reading a dead signal, which is the one way this mechanism can be visibly wrong — and the reason
/// the contract is "the outlives-its-removal state is the departure, and nothing else".
#[test]
#[ntest::timeout(30_000)]
fn a_departing_component_keeps_its_state_until_its_run_lands() {
    fn leaving(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
        let cx = Cx::new(Rc::clone(runtime));
        cx.enter_keyed(parent, || {
            component_scope_named()
                .path("Leaving")
                .source_file("unmount_disposal_tests.rs")
                .manifest(&[])
                .body(|| -> Element {
                    let exit =
                        super::presence::use_exit(super::super::anim::Transition::ease(0.25));
                    // A reader of the clock, so the run has something to advance for.
                    let _painted = exit.progress();
                    let _ordinal = use_signal(0u32);
                    Element::new(boxed("card"))
                })
                .call()
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![leaving(&runtime, "page")]);
    assert!(engine.rect(Key::from("card")).is_some(), "the card mounted");

    // The removal is decided here, and the departure is what keeps the card on screen.
    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("card")).is_some(),
        "a declared departure holds the box past its removal"
    );
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        1,
        "and its state is still its own while it paints out"
    );

    // Long enough for the quarter second to land at 60 Hz.
    for _ in 0..40 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("card")).is_none(),
        "the run lands and the box is purged"
    );
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        0,
        "the purge that follows the run is where the state goes"
    );
    assert_eq!(
        runtime.borrow().owned_scope_count(),
        0,
        "and the scope's owner record goes with it"
    );
}

/// The other half of "unmounting releases resources": the registrations a hook makes *outside* hook
/// memory.
///
/// A FLIP cell files two of them — a post-layout sample and a keepalive ticker — and both hold the
/// cell, which holds an element handle, which holds the runtime. That is a cycle: keeping either one
/// alive past the component keeps the whole session alive, which is why "the engine can be dropped"
/// and "the row released its state" are the same question asked twice.
#[test]
#[ntest::timeout(30_000)]
fn a_flip_cells_registrations_leave_with_its_component() {
    use super::super::anim::Spring;
    use super::use_layout;

    fn flipping(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
        let handle = ElementRef::new(Rc::clone(runtime));
        let cx = Cx::new(Rc::clone(runtime));
        cx.enter_keyed(parent, || {
            component_scope_named()
                .path("Flipping")
                .source_file("unmount_disposal_tests.rs")
                .manifest(&[])
                .body(|| -> Element {
                    let (_transform, _flip) = use_layout(handle.clone(), Spring::snappy());
                    let mut def = boxed("card");
                    def.element_ref = Some(handle.clone());
                    Element::new(def)
                })
                .call()
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let callbacks = runtime.borrow().post_layout_count();
    let tickers = runtime.borrow().ticker_count();

    let mut engine = mounted(&runtime, vec![flipping(&runtime, "page")]);
    assert!(engine.rect(Key::from("card")).is_some(), "the card mounted");
    assert!(
        runtime.borrow().post_layout_count() > callbacks,
        "the cell registered its sample"
    );
    assert!(
        runtime.borrow().ticker_count() > tickers,
        "and its keepalive ticker"
    );

    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();

    let state = runtime.borrow();
    assert_eq!(
        state.post_layout_count(),
        callbacks,
        "the sample left with the component, not with the session"
    );
    assert_eq!(
        state.ticker_count(),
        tickers,
        "and so did the clock that kept it asking for frames"
    );
}

/// The engine's own destructor, proven by reachability rather than by an empty incident list.
///
/// The graph is cyclic by construction — cells own handles, handles own the runtime, the runtime owns
/// the cells — so a session that does not cut its registrations at teardown never reclaims anything.
/// A `Weak` is the only assertion that can tell "dropped" from "leaked but quiet".
#[test]
#[ntest::timeout(30_000)]
fn a_session_that_used_motion_is_reclaimed_when_its_engine_goes() {
    use super::super::anim::Spring;
    use super::use_layout;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let weak = Rc::downgrade(&runtime);
    {
        let handle = ElementRef::new(Rc::clone(&runtime));
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("page", || {
            component_scope_named()
                .path("Flipping")
                .source_file("unmount_disposal_tests.rs")
                .manifest(&[])
                .body(|| -> Element {
                    let (_transform, _flip) = use_layout(handle.clone(), Spring::snappy());
                    let mut def = boxed("card");
                    def.element_ref = Some(handle.clone());
                    Element::new(def)
                })
                .call()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        for _ in 0..5 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }
    }
    // The engine is gone; the only handle left is this test's own.
    drop(runtime);
    assert!(
        weak.upgrade().is_none(),
        "a session with a live FLIP cell must still be reclaimable at teardown"
    );
}
