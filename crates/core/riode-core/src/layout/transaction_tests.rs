// Responsibility: Proves the layout transaction window — one landing, nesting as one window, a panic
// that still closes it, and a window that belongs to the session that opened it.

//! The window is session state. It used to be thread state, which meant two engines sharing one
//! thread shared one depth and one pending flag: engine A's window was consumed by whichever engine
//! laid out first, so A's boxes glided when they should have landed and B's landed when they should
//! have glided. The decision now lives on the reactive runtime and is handed to the tree once per
//! layout pass, which is why these tests drive that hand-off explicitly — the frame is what performs
//! it, and a test that skipped it would be asserting a flag nobody reads.

use super::super::imports::*;
use super::transaction;
use std::cell::RefCell;
use std::rc::Rc;

/// One session, ambient, as a handler's transaction would find it.
fn session() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

/// The frame's half of the contract, in two halves so the pass itself borrows the arena alone:
/// take the session's window and tell the tree, run the pass, then close it.
fn begin_pass(runtime: &Rc<RefCell<ReactiveRuntime>>, arena: &mut TreeArena) {
    let landing = runtime.borrow_mut().take_landing();
    arena.set_landing(landing);
}

fn end_pass(arena: &mut TreeArena) {
    arena.set_landing(false);
}

/// A box a placement could move, in a container that declares motion: what these probes are about is
/// a window refusing a glide, so the boxes have to be gliding boxes to begin with.
fn arena_with_one_box() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let id = arena.insert(LayoutNode::new(NodeKind::Group));
    let node = arena.get_mut(id);
    node.resolved_rect = ResolvedRect::builder()
        .x(10.0)
        .y(0.0)
        .width(20.0)
        .height(20.0)
        .build();
    node.style.layout_motion = true;
    (arena, id)
}

/// The whole promise: a move that happens inside a window seeds nothing, so the box is drawn where
/// layout put it on the very frame it moved.
#[test]
fn a_transaction_lands_its_moves() {
    let (runtime, _ambient) = session();
    let (mut arena, id) = arena_with_one_box();

    transaction(|| {});
    begin_pass(&runtime, &mut arena);
    arena.seed_motion(id, -10.0, 0.0);
    end_pass(&mut arena);

    assert!(
        arena.get(id).layout_offset.is_none(),
        "a write inside a transaction arrives, it does not glide"
    );
    assert!(!arena.has_layout_motion());
}

/// And the frame after it glides again — the window is one pass, not a switch.
#[test]
fn the_next_layout_glides_again() {
    let (runtime, _ambient) = session();
    let (mut arena, id) = arena_with_one_box();

    transaction(|| {});
    begin_pass(&runtime, &mut arena);
    end_pass(&mut arena);

    begin_pass(&runtime, &mut arena);
    arena.seed_motion(id, -10.0, 0.0);
    end_pass(&mut arena);

    assert!(
        arena.get(id).layout_offset.is_some(),
        "the window closed with the pass it covered"
    );
    assert!(arena.has_layout_motion(), "the box is gliding again");
}

/// Nesting is one window: an inner one that closes while an outer is still open must not re-enable
/// gliding halfway through — which is exactly what a boolean would do.
#[test]
fn nesting_is_one_window() {
    let (runtime, _ambient) = session();
    let (mut arena, id) = arena_with_one_box();
    let inner_box = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.get_mut(inner_box).style.layout_motion = true;

    let mut seen = Vec::new();
    transaction(|| {
        transaction(|| {});
        // The inner window closed, the outer one is still open.
        seen.push(runtime.borrow().landing_window_open());
    });

    begin_pass(&runtime, &mut arena);
    arena.seed_motion(inner_box, -5.0, 0.0);
    arena.seed_motion(id, -10.0, 0.0);
    end_pass(&mut arena);

    assert_eq!(seen, vec![true], "the outer window was still open");
    assert!(arena.get(id).layout_offset.is_none());
    assert!(!arena.has_layout_motion());
}

/// A body that unwinds closes the window on the way out. Without the guard, one panic would leave
/// every later box in the session landing instead of gliding, with nothing to point at.
#[test]
fn a_panic_still_closes_the_window() {
    let (runtime, _ambient) = session();

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        transaction(|| panic!("the body unwinds"));
    }));

    assert!(
        outcome.is_err(),
        "the panic propagates, the guard is not a catch"
    );
    assert!(
        !runtime.borrow().landing_window_open(),
        "the window closed with the unwind"
    );
    assert!(
        runtime.borrow_mut().take_landing(),
        "armed for the next pass"
    );
}

/// The window is armed once and consumed once: two frames do not keep landing because one
/// transaction happened.
#[test]
fn one_window_covers_one_pass() {
    let (runtime, _ambient) = session();
    assert!(
        !runtime.borrow_mut().take_landing(),
        "nothing is armed by default"
    );

    transaction(|| {});
    assert!(runtime.borrow_mut().take_landing());

    assert!(
        !runtime.borrow_mut().take_landing(),
        "closing twice is not a second window"
    );
}

/// Two sessions on one thread are two windows.
///
/// This is the half that a thread-local could not express: engine A opens a transaction, engine B
/// lays out, and neither engine's frame is affected by the other's window.
#[test]
fn one_sessions_window_does_not_land_anothers_pass() {
    let first_runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let first_ambient = ambient_guard(&first_runtime);
    let (mut first, first_box) = arena_with_one_box();
    transaction(|| {});
    drop(first_ambient);

    let second_runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _second_ambient = ambient_guard(&second_runtime);
    let (mut second, second_box) = arena_with_one_box();

    // Interleaved the wrong way round on purpose: the second session's pass runs while the first
    // session's window is still pending.
    begin_pass(&second_runtime, &mut second);
    second.seed_motion(second_box, -10.0, 0.0);
    end_pass(&mut second);

    begin_pass(&first_runtime, &mut first);
    first.seed_motion(first_box, -10.0, 0.0);
    end_pass(&mut first);

    assert!(
        second.get(second_box).layout_offset.is_some(),
        "the second window glided: it never opened a transaction"
    );
    assert!(
        first.get(first_box).layout_offset.is_none(),
        "and the first window still landed its own moves"
    );
}
