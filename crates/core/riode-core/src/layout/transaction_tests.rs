// Responsibility: Proves the layout transaction window — one landing, nesting as one window, and a
// panic that still closes it.

use super::{end_layout_pass, seeds_nothing, transaction};
use super::super::super::foundation::ResolvedRect;
use super::super::super::tree::{LayoutNode, NodeId, NodeKind, TreeArena};

/// A box a placement could move.
fn arena_with_one_box() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let id = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.get_mut(id).resolved_rect = ResolvedRect::new(10.0, 0.0, 20.0, 20.0);
    (arena, id)
}

/// The whole promise: a move that happens inside a window seeds nothing, so the box is drawn where
/// layout put it on the very frame it moved.
#[test]
fn a_transaction_lands_its_moves() {
    let (mut arena, id) = arena_with_one_box();

    transaction(|| arena.seed_motion(id, -10.0, 0.0));

    assert!(
        arena.get(id).layout_offset.is_none(),
        "a write inside a transaction arrives, it does not glide"
    );
    assert!(arena.layout_movers.is_empty());
}

/// And the frame after it glides again — the window is one pass, not a switch.
#[test]
fn the_next_layout_glides_again() {
    let (mut arena, id) = arena_with_one_box();
    transaction(|| {});

    end_layout_pass();
    arena.seed_motion(id, -10.0, 0.0);

    assert!(
        arena.get(id).layout_offset.is_some(),
        "the window closed with the pass it covered"
    );
    assert_eq!(arena.layout_movers.len(), 1, "the box is on the step list again");
}

/// Nesting is one window: an inner one that closes while an outer is still open must not re-enable
/// gliding halfway through — which is exactly what a boolean would do.
#[test]
fn nesting_is_one_window() {
    let (mut arena, id) = arena_with_one_box();

    transaction(|| {
        let inner = arena.insert(LayoutNode::new(NodeKind::Group));
        arena.get_mut(inner).resolved_rect = ResolvedRect::new(30.0, 0.0, 20.0, 20.0);
        transaction(|| arena.seed_motion(inner, -5.0, 0.0));
        // The inner window closed, the outer one is still open.
        arena.seed_motion(id, -10.0, 0.0);
    });

    assert!(arena.get(id).layout_offset.is_none());
    assert!(arena.layout_movers.is_empty());
}

/// A body that unwinds closes the window on the way out. Without the guard, one panic would leave
/// every later box in the process landing instead of gliding, with nothing to point at.
#[test]
fn a_panic_still_closes_the_window() {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        transaction(|| panic!("the body unwinds"));
    }));

    assert!(outcome.is_err(), "the panic propagates, the guard is not a catch");
    assert!(seeds_nothing(), "the window closed, so the pass it covers lands");

    end_layout_pass();
    assert!(!seeds_nothing());
}

/// The window is armed once and consumed once: two frames do not keep landing because one
/// transaction happened.
#[test]
fn one_window_covers_one_pass() {
    assert!(!seeds_nothing(), "no window is open by default");

    transaction(|| {});
    assert!(seeds_nothing());

    end_layout_pass();
    assert!(!seeds_nothing());

    end_layout_pass();
    assert!(!seeds_nothing(), "closing twice is not a second window");
}
