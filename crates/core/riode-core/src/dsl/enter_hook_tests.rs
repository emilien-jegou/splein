// Responsibility: Proof that a component can declare its own arrival with `use_enter` — the clock
// starts at mount, it is the component's own length, and it lands on its own signal.

//! `enter=` is an element declaration: it names axes on a tag. A component that wants to *paint* its
//! arrival — one that reads a clock rather than naming a trajectory — has no node to write it on,
//! which is exactly the problem `use_exit` solves for a departure. `use_enter` is that door, and the
//! two hooks are one mechanism from two sides: a lifetime with a signal, filed in a hook slot and
//! registered on the runtime against the building scope, found again by the node that mounts.
//!
//! What this pins, and what nothing else would: the run starts **from the hook**, not from an element
//! the body happened to write (there is none here), and the length is the argument's — a run that
//! ignored the declaration would land on the engine's default 0.2 s and still look plausible, so the
//! assertions are relative to 0.25 s rather than "eventually true".

use super::super::anim::Transition;
use super::super::reactive::hooks::Cx;
use super::imports::*;
use super::presence::{Enter, ExitDeclaration};
use super::unmount_disposal_tests::{boxed, mounted};
use super::{component_scope_named, Element};
use std::cell::RefCell;
use std::rc::Rc;

/// A component that declares a 0.25 s arrival and hands its clock back to the test.
fn arriving(runtime: &Rc<RefCell<ReactiveRuntime>>, clock: &Rc<RefCell<Option<Enter>>>) -> Element {
    let cx = Cx::new(Rc::clone(runtime));
    let hand_back = Rc::clone(clock);
    cx.enter_keyed("page", || {
        component_scope_named()
            .path("Arriving")
            .source_file("enter_hook_tests.rs")
            .manifest(&[])
            .body(move || -> Element {
                // No `enter=` anywhere in this tree: the declaration is this call.
                let enter = super::presence::use_enter(Transition::ease(0.25));
                hand_back.borrow_mut().replace(enter);
                Element::new(boxed("card"))
            })
            .call()
    })
}

/// The clock the body filed, once it has run.
fn filed(clock: &Rc<RefCell<Option<Enter>>>) -> Enter {
    clock
        .borrow()
        .expect("the body ran, so `use_enter` filed a clock")
}

/// The arrival starts at mount and is somewhere in the middle one frame in — a clock the component can
/// paint from, not a flag.
#[test]
#[ntest::timeout(30_000)]
fn a_component_that_asks_for_an_arrival_gets_a_clock_that_starts_at_mount() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = Rc::new(RefCell::new(None));
    let mut engine = mounted(&runtime, vec![arriving(&runtime, &clock)]);
    assert!(
        engine.rect(Key::from("card")).is_some(),
        "the component mounted"
    );

    let enter = filed(&clock);
    let progress = enter.progress().get();
    assert!(
        progress > 0.0 && progress < 0.25,
        "one frame into a 0.25 s arrival the component is just started: {progress}"
    );
    assert!(!enter.done().get(), "and it has not landed");
}

/// It lands exactly when its own length says, on its own signal — so a component paints its arrival
/// without the call site naming a trajectory.
#[test]
#[ntest::timeout(30_000)]
fn the_arrival_lands_on_the_length_the_component_asked_for() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = Rc::new(RefCell::new(None));
    let mut engine = mounted(&runtime, vec![arriving(&runtime, &clock)]);
    let enter = filed(&clock);

    // 0.15 s of 0.25 s: still travelling.
    for _ in 0..9 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let mid = enter.progress().get();
    assert!(
        mid > 0.3 && mid < 0.95,
        "halfway through a 0.25 s arrival: {mid}"
    );
    assert!(!enter.done().get(), "and still travelling");

    // Past 0.25 s: landed, and the clock says so.
    for _ in 0..10 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert_eq!(enter.progress().get(), 1.0, "the arrival landed");
    assert!(enter.done().get(), "and reported it");
}

/// `enter=` wins, because the two are alternatives rather than a sum: an element that states its own
/// trajectory is not also given a clock, and the hook's signal stays where it was filed — at zero.
#[test]
#[ntest::timeout(30_000)]
fn an_element_that_declares_its_trajectory_is_not_also_given_a_clock() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = Rc::new(RefCell::new(None));
    let cx = Cx::new(Rc::clone(&runtime));
    let hand_back = Rc::clone(&clock);
    let tree = cx.enter_keyed("page", || {
        component_scope_named()
            .path("Declared")
            .source_file("enter_hook_tests.rs")
            .manifest(&[])
            .body(move || -> Element {
                let enter = super::presence::use_enter(Transition::ease(0.25));
                hand_back.borrow_mut().replace(enter);
                let mut card = boxed("card");
                card.enter = ExitDeclaration::parse("opacity 0", Transition::ease(0.1));
                Element::new(card)
            })
            .call()
    });
    let mut engine = mounted(&runtime, vec![tree]);
    let enter = filed(&clock);
    for _ in 0..12 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert_eq!(
        enter.progress().get(),
        0.0,
        "the element stated the trajectory, so the hook's clock was not started",
    );
    assert!(!enter.done().get(), "and it never lands");
}
