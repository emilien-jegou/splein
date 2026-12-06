// Responsibility: Proof that a press belongs to the control it landed on — a nested control that
// stops `pointer-down` keeps every ancestor's press handler from running, which is what keeps a
// reorder grab from starting on a press inside the row.

use super::event::{PointerButton, PointerEvent, PointerId, PointerPhase};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::imports::*;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::new(x, y, w, h);
    node
}

/// A row with a control inside it, the shape of a reorderable row that carries a checkbox.
fn row_with_a_control() -> (TreeArena, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 400.0, 400.0));
    let row = arena.insert(box_at(0.0, 0.0, 400.0, 100.0));
    let control = arena.insert(box_at(300.0, 20.0, 40.0, 40.0));
    arena.set_children(row, vec![control]);
    arena.set_children(root, vec![row]);
    (arena, root, row, control)
}

fn event(phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase,
        id: PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// Installs a press handler on `id` that counts its calls and answers `verdict`.
fn install_press(
    arena: &mut TreeArena,
    id: NodeId,
    verdict: Propagation,
    hits: Rc<RefCell<u32>>,
) {
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {
            *hits.borrow_mut() += 1;
            verdict
        }),
        ..Default::default()
    });
}

#[test]
fn a_control_that_stops_the_press_keeps_it_from_the_row() {
    // The rule a reorder grab rests on. A row that grabs on any press inside it steals the click
    // from a checkbox or a slider it contains; the fix is not a heuristic about which node "looks
    // interactive" — it is that the control claims the press by answering `Stop`, exactly as the
    // scroll thumb and the scrollbar drag already do.
    let (mut arena, root, row, control) = row_with_a_control();
    let row_hits = Rc::new(RefCell::new(0));
    let control_hits = Rc::new(RefCell::new(0));
    install_press(&mut arena, row, Propagation::Bubble, Rc::clone(&row_hits));
    install_press(&mut arena, control, Propagation::Stop, Rc::clone(&control_hits));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));

    assert_eq!(*control_hits.borrow(), 1, "the control owns the press");
    assert_eq!(
        *row_hits.borrow(),
        0,
        "and the row's grab never runs, so nothing was held"
    );
}

#[test]
fn a_control_that_bubbles_lets_the_row_start_its_grab() {
    // The other side of the same rule, and the one that keeps a plain row draggable: bubbling is
    // observing, not claiming.
    let (mut arena, root, row, control) = row_with_a_control();
    let row_hits = Rc::new(RefCell::new(0));
    let control_hits = Rc::new(RefCell::new(0));
    install_press(&mut arena, row, Propagation::Bubble, Rc::clone(&row_hits));
    install_press(&mut arena, control, Propagation::Bubble, Rc::clone(&control_hits));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));

    assert_eq!(*control_hits.borrow(), 1);
    assert_eq!(*row_hits.borrow(), 1, "the row still knows a press landed on it");
}

#[test]
fn a_press_beside_the_control_still_reaches_the_row() {
    // The control claims the presses that land on it, not the ones near it: hit testing decides,
    // and a grab must work when the user presses the row's empty space.
    let (mut arena, root, row, control) = row_with_a_control();
    let row_hits = Rc::new(RefCell::new(0));
    let control_hits = Rc::new(RefCell::new(0));
    install_press(&mut arena, row, Propagation::Bubble, Rc::clone(&row_hits));
    install_press(&mut arena, control, Propagation::Stop, Rc::clone(&control_hits));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 20.0, 40.0));

    assert_eq!(*control_hits.borrow(), 0, "the press was not on the control");
    assert_eq!(*row_hits.borrow(), 1, "so the row grabs");
}
