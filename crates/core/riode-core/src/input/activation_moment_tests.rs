// Responsibility: Proof that moving a click's moment moves nothing else — the same payload, the same
// delivery walk, the same qualifications as a release.

use super::activation_fixtures::*;
use super::event::{PointerEvent, PointerPhase};
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn a_press_activated_click_is_asked_with_the_count_its_release_would_have_landed() {
    let (mut arena, root, _inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    press_then_release(&mut arena, &mut router, root);
    press_then_release(&mut arena, &mut router, root);

    let counts: Vec<u32> = seen.borrow().iter().map(|info| info.click_count).collect();
    assert_eq!(counts, vec![1, 2], "one click per gesture, counted 1 then 2");
}

#[test]
fn a_press_a_listener_claimed_does_not_activate() {
    let (mut arena, root, inner) = nested_boxes();
    arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        capture_press: super::handler::Handler::new(move |_: &PointerEvent| Propagation::Stop),
        ..Default::default()
    });
    let seen = clicks(&mut arena, inner);

    let mut router = PointerRouter::new();
    press_then_release(&mut arena, &mut router, root);
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

#[test]
fn a_stopped_pointer_down_denies_the_click_it_stopped() {
    // The release denies a box its click when its `pointer-up` stops the walk; the press denies it
    // the same way, so the two moments stay one behaviour with two clocks.
    let (mut arena, root, _inner) = nested_boxes();
    arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: super::handler::Handler::new(move |_: &PointerEvent| Propagation::Stop),
        ..Default::default()
    });
    let seen = clicks(&mut arena, root);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

#[test]
fn a_secondary_press_does_not_activate() {
    // The moment moves; what counts as a click does not. A right-click on a trigger is a context
    // menu, and a trigger that opened its panel on one would fight the menu for the same gesture.
    use super::event::PointerButton;
    let (mut arena, root, _inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press(PointerButton::Secondary, PointerPhase::Down));
    router.dispatch(&mut arena, root, &press(PointerButton::Secondary, PointerPhase::Up));
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

#[test]
fn a_stop_ends_the_walk_on_the_press_as_it_does_on_the_release() {
    // `Propagation::Stop` from an inner box must not reach the outer one at either moment — a press
    // that swallowed the click cannot also hand it to its parent.
    let (mut arena, root, inner) = nested_boxes();
    arena.get_mut(inner).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        click: super::handler::Handler::new(move |_: &super::event::ClickInfo| Propagation::Stop),
        ..Default::default()
    });
    let outer = clicks(&mut arena, root);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert!(outer.borrow().is_empty(), "the inner box stopped the walk");
}
