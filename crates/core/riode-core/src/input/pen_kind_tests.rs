// Responsibility: Proof that a pointer says what is pointing — a pen hovers before it touches, and
// the hover payload carries the identity so a preview can be a pen's preview.

use super::event::{HoverInfo, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase};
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

fn card() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    (arena, root)
}

fn event(kind: PointerKind, phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind,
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

/// Logs `(kind, force)` for every enter and leave on `id`.
fn install_hover(
    arena: &mut TreeArena,
    id: NodeId,
    log: Rc<RefCell<Vec<(&'static str, HoverInfo)>>>,
) {
    let entered = Rc::clone(&log);
    let left = Rc::clone(&log);
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_enter: Handler::new(move |info: &HoverInfo| {
            entered.borrow_mut().push(("enter", *info));
        }),
        pointer_leave: Handler::new(move |info: &HoverInfo| {
            left.borrow_mut().push(("leave", *info));
        }),
        ..Default::default()
    });
}

#[test]
fn a_pen_in_proximity_enters_and_leaves_without_touching() {
    // The whole point of the kind: a stylus 5 mm above the glass reports a position with no button
    // and no contact, and enter/leave was already the right life for it — what was missing was being
    // able to tell it from a mouse resting over the same box.
    let (mut arena, root) = card();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_hover(&mut arena, root, Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Pen, PointerPhase::Move, 50.0, 50.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Pen, PointerPhase::Move, 400.0, 400.0),
    );

    let seen = log.borrow().clone();
    assert_eq!(seen.len(), 2, "an approach and a departure: {seen:?}");
    assert_eq!(seen[0].0, "enter");
    assert_eq!(seen[0].1.kind, PointerKind::Pen);
    assert_eq!(seen[1].0, "leave");
    assert_eq!(seen[1].1.kind, PointerKind::Pen);
}

#[test]
fn a_mouse_reports_itself_and_no_pressure() {
    // Nothing that existed before the field changed: a mouse is `Mouse` and `force: None`, which is
    // what "the device has no pressure" means — not `Some(0.0)`.
    let (mut arena, root) = card();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_hover(&mut arena, root, Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Mouse, PointerPhase::Move, 50.0, 50.0),
    );

    let seen = log.borrow().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].1.kind, PointerKind::Mouse);
    assert_eq!(seen[0].1.force, None);
}

#[test]
fn hover_pressure_rides_along_when_the_tablet_reports_it() {
    let (mut arena, root) = card();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_hover(&mut arena, root, Rc::clone(&log));

    let mut approaching = event(PointerKind::Pen, PointerPhase::Move, 50.0, 50.0);
    approaching.force = Some(0.15);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &approaching);

    let seen = log.borrow().clone();
    assert_eq!(
        seen[0].1.force,
        Some(0.15),
        "hover pressure is carried, not dropped"
    );
}

#[test]
fn a_pen_press_is_a_press_and_the_click_is_not_a_hover() {
    // Hover is proximity, a press is contact: the same kind, two lives, and the handler sees only
    // the one it declared.
    let (mut arena, root) = card();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_hover(&mut arena, root, Rc::clone(&log));
    let pressed = Rc::new(RefCell::new(0));
    let sink = Rc::clone(&pressed);
    let handlers = arena.get(root).state.input.handlers.get().cloned();
    let mut set = HandlerSet::default();
    if let Some(existing) = handlers {
        set.pointer_enter = existing.pointer_enter.clone();
        set.pointer_leave = existing.pointer_leave.clone();
    }
    set.pointer_down = Handler::new(move |_: &PointerEvent| {
        *sink.borrow_mut() += 1;
        Propagation::Bubble
    });
    arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(set);

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Pen, PointerPhase::Move, 50.0, 50.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Pen, PointerPhase::Down, 50.0, 50.0),
    );

    assert_eq!(*pressed.borrow(), 1, "the pen touching is a press");
    assert_eq!(log.borrow().len(), 1, "and it did not re-enter");
}

#[test]
fn the_kind_defaults_to_a_mouse() {
    // Every bridge that cannot say more says nothing, and nothing is a mouse: that is what keeps
    // the field from being a behaviour change for everything written before it.
    assert_eq!(PointerKind::default(), PointerKind::Mouse);
    assert!(PointerKind::Pen.is_pen());
    assert!(!PointerKind::Touch.is_pen());
}

#[test]
fn only_the_drag_phase_is_a_drag_phase() {
    // The accessor answers the phase, not "is a button held": a press that has not moved and a
    // release both answer false, and the tracker is what knows a drag is live.
    let phases = [
        (PointerPhase::Down, false),
        (PointerPhase::Up, false),
        (PointerPhase::Move, false),
        (PointerPhase::Drag, true),
    ];
    for (phase, expected) in phases {
        assert_eq!(
            event(PointerKind::Mouse, phase, 10.0, 10.0).is_drag_phase(),
            expected,
            "{phase:?}"
        );
    }
}

#[test]
fn a_leave_carries_the_last_position_inside() {
    // The move that reports a leave has already carried the pointer out of the box, so its own
    // position is the destination. A handler answering "which edge did I exit by" needs the point
    // it was still inside.
    let (mut arena, root) = card();
    let log = Rc::new(RefCell::new(Vec::new()));
    install_hover(&mut arena, root, Rc::clone(&log));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Mouse, PointerPhase::Move, 20.0, 30.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Mouse, PointerPhase::Move, 190.0, 40.0),
    );
    // A diagonal exit: the destination is far outside on both axes.
    router.dispatch(
        &mut arena,
        root,
        &event(PointerKind::Mouse, PointerPhase::Move, 400.0, 400.0),
    );

    let seen = log.borrow().clone();
    assert_eq!(seen.len(), 2, "one enter and one leave: {seen:?}");
    assert_eq!(
        seen[0].1.position,
        Point::new(20.0, 30.0),
        "the enter is where it came in"
    );
    assert_eq!(
        seen[1].1.position,
        Point::new(190.0, 40.0),
        "the leave is the last position inside, not the destination"
    );
}
