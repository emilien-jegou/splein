// Responsibility: Proof of the focus-request drain — a box's request descends to its field, focuses it, and collapses the caret.

use super::drain;
use super::super::imports::*;
use super::request_content_focus;
use super::super::router::PointerRouter;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// An editable run with no layout and no paint; its span is the one the
/// router writes, exactly as the remount rule demands.
#[derive(Default)]
struct Field {
    span: RefCell<Option<super::super::selection::ContentSpan>>,
}

impl Primitive for Field {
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
    fn selectable(&self) -> bool {
        true
    }
    fn editable(&self) -> bool {
        true
    }
    fn content(&self) -> Option<String> {
        Some(String::new())
    }
    fn selected_span(&self, _state: &NodeState) -> Option<super::super::selection::ContentSpan> {
        self.span.borrow().clone()
    }
    fn set_selected_span(
        &self,
        _state: &mut NodeState,
        span: Option<super::super::selection::ContentSpan>,
    ) {
        *self.span.borrow_mut() = span;
    }
}

/// root → box (the request's target) → run (the field the box stands for).
fn document() -> (Rc<RefCell<ReactiveRuntime>>, TreeArena, NodeId, NodeId) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let field = arena.insert(LayoutNode::new(NodeKind::Group));
    let run = arena.insert(LayoutNode::new(NodeKind::Leaf(Rc::new(Field::default()) as Rc<dyn Primitive>)));
    arena.set_children(field, vec![run]);
    arena.set_children(root, vec![field]);
    let bits = AxisBits::from_specs(&[FOCUSED]);
    arena.get_mut(field).state.input.axes = Some(bits);
    (runtime, arena, field, run)
}

#[test]
fn a_focus_request_descends_to_the_field_and_collapses_the_caret() {
    let (runtime, mut arena, field, run) = document();
    let handle = ElementRef::new(runtime);
    handle.bind(&arena, field);
    request_content_focus(&handle);

    let mut router = PointerRouter::new();
    assert!(
        drain(&mut arena, &mut router),
        "the request resolved"
    );
    assert_eq!(
        router.focused(),
        Some(run),
        "the box's field is the focus owner"
    );
    let span = arena
        .get(run)
        .kind
        .primitive()
        .and_then(|p| p.selected_span(&arena.get(run).state));
    assert_eq!(
        span.map(|s| (s.anchor, s.focus)),
        Some((0, 0)),
        "a fresh focus starts the caret at the field's start"
    );
}

#[test]
fn an_unbound_request_is_dropped_without_focus() {
    let (runtime, mut arena, _field, _run) = document();
    // Never bound: the element is not on screen, and focus is a fact about
    // what is on screen, not a promise to remember.
    request_content_focus(&ElementRef::new(runtime));

    let mut router = PointerRouter::new();
    assert!(!drain(&mut arena, &mut router));
    assert_eq!(router.focused(), None, "nothing was focused");
}

#[test]
fn an_already_focused_field_does_not_refocus() {
    let (runtime, mut arena, field, run) = document();
    let handle = ElementRef::new(runtime);
    handle.bind(&arena, field);
    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(run));
    let before = arena.get(run).state.core.dirty;

    request_content_focus(&handle);
    assert!(
        !drain(&mut arena, &mut router),
        "the field already owns focus: the request is a no-op"
    );
    assert_eq!(
        arena.get(run).state.core.dirty, before,
        "no repaint was demanded"
    );
}
