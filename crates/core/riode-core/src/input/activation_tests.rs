// Responsibility: Proof that a click's moment is derived from what the press chain can take back — the
// press when nothing can, the release when anything can.

use super::activation_fixtures::*;
use super::event::{PointerEvent, PointerPhase};
use super::imports::*;
use super::handlers::{HandlerSet, NodeHandlers};
use super::router::PointerRouter;
use super::Activation;
use std::cell::RefCell;
use std::rc::Rc;

fn handler(name: &str) -> HandlerSet {
    let mut handlers = HandlerSet::default();
    match name {
        "drag" => handlers.drag_start = super::handler::Handler::new(move |_: &crate::input::event::DragInfo| {}),
        "swipe" => handlers.swipe = super::handler::Handler::new(move |_: &crate::input::event::SwipeInfo| {}),
        "long-press" => handlers.long_press = super::handler::Handler::new(move |_: &crate::input::event::LongPressInfo| {}),
        "pointer-up" => handlers.pointer_up = super::handler::Handler::new(move |_: &crate::input::event::PointerEvent| {}),
        other => panic!("no such handler: {other}"),
    }
    handlers
}

#[test]
fn a_bare_click_is_answered_at_the_press_because_nothing_can_take_it_back() {
    // The default, and the whole point of deriving it: a trigger holding no gesture pays nothing for
    // the half of the press it never used.
    let (mut arena, root, _inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert_eq!(seen.borrow().len(), 1, "asked on the way down");

    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 40.0, 40.0));
    assert_eq!(seen.borrow().len(), 1, "and not again at the release");
}

#[test]
fn every_way_a_press_can_be_taken_back_holds_the_click_to_the_release() {
    // One term per assertion: a term missing from `press_cancellable` is a click that fires when the
    // user meant to drag, so each is proven rather than trusted.
    for name in ["drag", "swipe", "long-press", "pointer-up"] {
        let (mut arena, root, inner) = nested_boxes();
        arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(handler(name));
        let seen = clicks(&mut arena, inner);

        let mut router = PointerRouter::new();
        router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
        assert!(seen.borrow().is_empty(), "`on:{name}` above the box waits");

        router.dispatch(&mut arena, root, &event(PointerPhase::Up, 40.0, 40.0));
        assert_eq!(seen.borrow().len(), 1, "`on:{name}`: and lands on the release");
    }
}

#[test]
fn a_clickable_run_holds_the_click_to_the_release() {
    let (mut arena, root, inner) = nested_boxes();
    let mut run = LayoutNode::new(NodeKind::Leaf(Rc::new(Span)));
    run.resolved_rect = ResolvedRect::builder().x(0.0).y(0.0).width(100.0).height(100.0).build();
    let span = arena.insert(run);
    arena.set_children(inner, vec![span]);
    let seen = clicks(&mut arena, root);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert!(seen.borrow().is_empty(), "a span resolves at the release's point");

    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 40.0, 40.0));
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_contact_that_can_be_joined_holds_the_click_to_the_release() {
    // Two fingers must still be one tap: a click fired at the first contact could not be taken back
    // when the second one arrives, so a touch press waits. A mouse press cannot be joined.
    let (mut arena, root, _inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let touch = PointerEvent {
        kind: crate::input::PointerKind::Touch,
        ..event(PointerPhase::Down, 40.0, 40.0)
    };
    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &touch);
    assert!(seen.borrow().is_empty(), "a finger waits for its release");
}

#[test]
fn a_box_can_overrule_the_derivation_either_way() {
    // `up` inside a chain nothing can cancel, and `down` inside one that can: the escape hatches.
    let (mut arena, root, inner) = nested_boxes();
    arena.get_mut(inner).style.activation = Activation::Up;
    let withheld = clicks(&mut arena, inner);
    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert!(withheld.borrow().is_empty(), "`up` waits even with a clean chain");

    let (mut arena, root, inner) = nested_boxes();
    arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(handler("drag"));
    arena.get_mut(inner).style.activation = Activation::Down;
    let forced = clicks(&mut arena, inner);
    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert_eq!(forced.borrow().len(), 1, "`down` fires despite the drag above");
}

#[test]
fn the_derivation_is_a_pure_function_of_the_declaration_and_the_chain() {
    assert!(Activation::Auto.activates_on_down(false));
    assert!(!Activation::Auto.activates_on_down(true));
    assert!(!Activation::Up.activates_on_down(false));
    assert!(!Activation::Up.activates_on_down(true));
    assert!(Activation::Down.activates_on_down(false));
    assert!(Activation::Down.activates_on_down(true));
}
