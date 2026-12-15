// Responsibility: Proof that a press belongs to the control it landed on — a nested control that
// stops `pointer-down` keeps every ancestor's press handler from running, which is what keeps a
// reorder grab from starting on a press inside the row — and that an ancestor can claim the press
// first through the capture pass.

use super::event::{ClickInfo, PointerButton, PointerEvent, PointerId, PointerPhase};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers, Propagation};
use super::imports::*;
use super::router::PointerRouter;
use std::cell::RefCell;
use std::rc::Rc;

fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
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
fn install_press(arena: &mut TreeArena, id: NodeId, verdict: Propagation, hits: Rc<RefCell<u32>>) {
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
    install_press(
        &mut arena,
        control,
        Propagation::Stop,
        Rc::clone(&control_hits),
    );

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
    install_press(
        &mut arena,
        control,
        Propagation::Bubble,
        Rc::clone(&control_hits),
    );

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));

    assert_eq!(*control_hits.borrow(), 1);
    assert_eq!(
        *row_hits.borrow(),
        1,
        "the row still knows a press landed on it"
    );
}

#[test]
fn a_press_beside_the_control_still_reaches_the_row() {
    // The control claims the presses that land on it, not the ones near it: hit testing decides,
    // and a grab must work when the user presses the row's empty space.
    let (mut arena, root, row, control) = row_with_a_control();
    let row_hits = Rc::new(RefCell::new(0));
    let control_hits = Rc::new(RefCell::new(0));
    install_press(&mut arena, row, Propagation::Bubble, Rc::clone(&row_hits));
    install_press(
        &mut arena,
        control,
        Propagation::Stop,
        Rc::clone(&control_hits),
    );

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 20.0, 40.0));

    assert_eq!(
        *control_hits.borrow(),
        0,
        "the press was not on the control"
    );
    assert_eq!(*row_hits.borrow(), 1, "so the row grabs");
}

/// Installs a capture handler on `id` that counts its calls and answers `verdict`.
fn install_capture(
    arena: &mut TreeArena,
    id: NodeId,
    verdict: Propagation,
    hits: Rc<RefCell<u32>>,
) {
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        capture_press: Handler::new(move |_: &PointerEvent| {
            *hits.borrow_mut() += 1;
            verdict
        }),
        ..Default::default()
    });
}

#[test]
fn a_capture_handler_sees_the_press_before_the_control_it_landed_on() {
    // The one order bubbling cannot express: the row is an ancestor, so without capture it learns
    // about the press only after the control has decided what it means. A menu that closes on an
    // outside click, an overlay that swallows what lands under it, or a drag surface that wants the
    // gesture before a control reads it as a click all need to be asked first.
    let (mut arena, root, row, control) = row_with_a_control();
    let order = Rc::new(RefCell::new(Vec::new()));
    let row_capture = Rc::clone(&order);
    let control_order = Rc::clone(&order);
    arena.get_mut(row).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        capture_press: Handler::new(move |_: &PointerEvent| {
            row_capture.borrow_mut().push("row");
            Propagation::Bubble
        }),
        ..Default::default()
    });
    arena.get_mut(control).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {
            control_order.borrow_mut().push("control");
            Propagation::Bubble
        }),
        ..Default::default()
    });

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));

    assert_eq!(
        *order.borrow(),
        vec!["row", "control"],
        "the ancestor's capture runs first, then the target's own handler"
    );
}

#[test]
fn a_capture_claim_keeps_the_press_from_every_descendant() {
    // `Stop` in the capture pass is a claim, not an observation: this is the prevent-default half.
    // Nothing inside the claiming box sees the press at all, which is what makes a modal or an
    // overlay's scrim a single declaration.
    let (mut arena, root, row, control) = row_with_a_control();
    let capture_hits = Rc::new(RefCell::new(0));
    let control_hits = Rc::new(RefCell::new(0));
    install_capture(&mut arena, row, Propagation::Stop, Rc::clone(&capture_hits));
    install_press(
        &mut arena,
        control,
        Propagation::Bubble,
        Rc::clone(&control_hits),
    );

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));

    assert_eq!(*capture_hits.borrow(), 1, "the ancestor was asked");
    assert_eq!(
        *control_hits.borrow(),
        0,
        "and the box the press landed on never heard about it"
    );
}

#[test]
fn a_capture_claim_delivers_no_click_when_the_pointer_lifts() {
    // The half a bubbling `Stop` cannot reach. A scrim that swallows a press would otherwise hand
    // the button underneath a click on release — the press was taken, so the click that would have
    // followed it has to go too.
    let (mut arena, root, row, control) = row_with_a_control();
    let clicks = Rc::new(RefCell::new(0));
    let counting = Rc::clone(&clicks);
    arena.get_mut(control).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        click: Handler::new(move |_: &ClickInfo| {
            *counting.borrow_mut() += 1;
            Propagation::Bubble
        }),
        ..Default::default()
    });
    install_capture(&mut arena, row, Propagation::Stop, Rc::new(RefCell::new(0)));

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));
    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 320.0, 40.0));

    assert_eq!(*clicks.borrow(), 0, "a claimed press releases nothing");
}

#[test]
fn an_unclaimed_press_still_delivers_its_click() {
    // The control that keeps the capture pass honest: a handler that answers `Bubble` must leave the
    // press exactly as it was, or every overlay in the tree would eat the clicks behind it.
    let (mut arena, root, row, control) = row_with_a_control();
    let clicks = Rc::new(RefCell::new(0));
    let counting = Rc::clone(&clicks);
    arena.get_mut(control).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        click: Handler::new(move |_: &ClickInfo| {
            *counting.borrow_mut() += 1;
            Propagation::Bubble
        }),
        ..Default::default()
    });
    install_capture(
        &mut arena,
        row,
        Propagation::Bubble,
        Rc::new(RefCell::new(0)),
    );

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &event(PointerPhase::Down, 320.0, 40.0));
    router.dispatch(&mut arena, root, &event(PointerPhase::Up, 320.0, 40.0));

    assert_eq!(*clicks.borrow(), 1, "an observed press is still a click");
}
