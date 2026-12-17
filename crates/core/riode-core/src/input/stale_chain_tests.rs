// Responsibility: Proof that a live press survives its nodes being freed — the chains are a record of
// a moment, not a promise that the boxes they name still exist.

use super::activation_fixtures::*;
use super::event::PointerPhase;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn a_release_after_the_pressed_node_is_gone_does_not_panic() {
    // What a real session does: a rebuild replaces the subtree the press landed in (a hot reload, or a
    // click that mounts a panel above the box it was on), and the release then dispatches against ids
    // from the arena that no longer holds them. Giving back a `pressed` axis nobody holds is not a
    // failure, so this used to abort on `write_axis_bit`'s own read.
    let (mut arena, root, _inner) = nested_boxes();
    let seen = Rc::new(RefCell::new(Vec::new()));
    install_click(&mut arena, root, Rc::clone(&seen));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert_eq!(seen.borrow().len(), 1, "the click landed at the press");

    arena.remove_with(root, |_, _| {});
    assert!(!arena.is_valid(root), "the subtree is gone");

    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 40.0, 40.0));
    assert!(router.press_chain.is_empty(), "and the press was released");
}

#[test]
fn a_release_after_an_axis_bearing_ancestor_is_gone_does_not_panic() {
    // The same hazard on the other list: `pressed_axes` is written for every box the press walked
    // that declares the axis, so an ancestor can outlive the press by being freed before its release.
    let (mut arena, root, inner) = nested_boxes();
    let seen = clicks(&mut arena, inner);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    assert_eq!(seen.borrow().len(), 1);

    arena.remove_with(root, |_, _| {});
    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 40.0, 40.0));
    assert!(router.press_chain.is_empty());
}
