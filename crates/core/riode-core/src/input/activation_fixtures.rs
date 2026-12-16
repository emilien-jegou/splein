// Responsibility: The trees, pointer events and recording handlers the activation proofs are read from.

use super::event::{ClickInfo, PointerButton, PointerEvent, PointerId, PointerPhase};
use super::handler::Handler;
use super::handlers::{HandlerSet, NodeHandlers};
use super::imports::*;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn box_at(x: f32, y: f32, w: f32, h: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.resolved_rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    node
}

/// A root box with an inner box laid over its top-left quarter.
pub(super) fn nested_boxes() -> (TreeArena, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(box_at(0.0, 0.0, 200.0, 200.0));
    let inner = arena.insert(box_at(0.0, 0.0, 100.0, 100.0));
    arena.set_children(root, vec![inner]);
    (arena, root, inner)
}

/// A mouse press or release inside both boxes.
pub(super) fn event(phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase,
        id: PointerId(0),
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

pub(super) fn press(button: PointerButton, phase: PointerPhase) -> PointerEvent {
    PointerEvent {
        button,
        ..event(phase, 40.0, 40.0)
    }
}

pub(super) fn install_click(arena: &mut TreeArena, id: NodeId, seen: Rc<RefCell<Vec<ClickInfo>>>) {
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        click: Handler::new(move |info: &ClickInfo| {
            seen.borrow_mut().push(*info);
        }),
        ..Default::default()
    });
}

/// Records every click this box is asked for, keeping the handlers it already carries.
pub(super) fn clicks(arena: &mut TreeArena, id: NodeId) -> Rc<RefCell<Vec<ClickInfo>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&seen);
    let mut handlers = arena
        .get(id)
        .state
        .input
        .handlers
        .get()
        .cloned()
        .unwrap_or_default();
    handlers.click = Handler::new(move |info: &ClickInfo| {
        recorder.borrow_mut().push(*info);
    });
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(handlers);
    seen
}

pub(super) fn press_then_release(arena: &mut TreeArena, router: &mut super::router::PointerRouter, root: NodeId) {
    router.dispatch(arena, root, &event(PointerPhase::Down, 40.0, 40.0));
    router.dispatch(arena, root, &event(PointerPhase::Up, 40.0, 40.0));
}

/// A leaf that hosts clickable content and paints nothing: a styled span with its own `on:click`.
///
/// It exists because `content_click` hit-tests the span at the click's position, so a click fired at
/// the press would resolve against the press's point — the term in `press_cancellable` that keeps the
/// release is only believed if a test would fail without it.
pub(super) struct Span;

impl Primitive for Span {
    fn measure(&self, _style: &NodeStyle, _state: &mut NodeState, _ctx: &MeasureCtx) -> IntrinsicSize {
        IntrinsicSize::default()
    }

    fn paint(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &mut PaintContext,
        _bounds: ResolvedRect,
    ) {
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn has_clickable_content(&self) -> bool {
        true
    }
}
