// Responsibility: Proof of focus-within — focus bits walk the declaring chain, and an empty field's press takes focus.

use super::super::dsl::axis::Axes;
use super::imports::*;
use super::router::PointerRouter;
use super::selection_tests::Run;
use super::PointerEvent;
/// A field document: a box group that declares `@focused`, wrapped in an
/// outer group that does not, around an editable run. Returns the arena, the
/// run, and the box's mask handle — what the box's ring condition holds.
fn field_document(text: &'static str) -> (TreeArena, NodeId, NodeId, Axes) {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let field = arena.insert(LayoutNode::new(NodeKind::Group));
    let run = arena.insert(LayoutNode::new(NodeKind::Leaf(Run::new(text, None))));
    arena.set_children(field, vec![run]);
    arena.set_children(root, vec![field]);
    let bits = AxisBits::from_specs(&[FOCUSED]);
    let handle = bits.handle.clone();
    arena.get_mut(field).state.input.axes = Some(bits);
    (arena, run, field, handle)
}

#[test]
fn focus_bits_write_along_the_chain_and_clear_on_blur() {
    let (mut arena, run, _field, handle) = field_document("seeded");
    let mut router = PointerRouter::new();

    router.set_focus(&mut arena, Some(run));
    assert_eq!(router.focused(), Some(run));
    assert!(
        handle.has("focused"),
        "the focus owner is inside the box: the box's focused bit is set"
    );

    router.set_focus(&mut arena, None);
    assert!(
        !handle.has("focused"),
        "focus left: the box's focused bit is clear"
    );
}

#[test]
fn focus_moving_between_fields_clears_the_field_left_behind() {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let mut handles = Vec::new();
    let mut runs = Vec::new();
    for text in ["first", "second"] {
        let field = arena.insert(LayoutNode::new(NodeKind::Group));
        let run = arena.insert(LayoutNode::new(NodeKind::Leaf(Run::new(text, None))));
        arena.set_children(field, vec![run]);
        arena.set_children(root, vec![field]); // siblings under one root
        let bits = AxisBits::from_specs(&[FOCUSED]);
        handles.push(bits.handle.clone());
        arena.get_mut(field).state.input.axes = Some(bits);
        runs.push(run);
    }

    let mut router = PointerRouter::new();
    router.set_focus(&mut arena, Some(runs[0]));
    assert!(
        handles[0].has("focused"),
        "the first field's box sees the owner"
    );
    assert!(!handles[1].has("focused"), "the other box does not");

    router.set_focus(&mut arena, Some(runs[1]));
    assert!(
        !handles[0].has("focused"),
        "the focus moved: the field left behind stops ringing"
    );
    assert!(handles[1].has("focused"), "the field taken starts ringing");
}

// ── Pressing an empty field takes focus ──────────────────────────────────

#[test]
fn pressing_an_empty_editable_run_takes_focus() {
    let (mut arena, run, _field, handle) = field_document("");
    arena.get_mut(run).resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(280.0)
        .height(36.0)
        .build();
    let mut router = PointerRouter::new();
    router.root = Some(_field);
    // The press chain the press handler built for a press on the run: the
    // run deepest, then its ancestors.
    router.press_chain = vec![run];

    router.press_selection(
        &mut arena,
        &super::PointerEvent {
            kind: crate::input::PointerKind::Mouse,
            force: None,
            position: crate::foundation::Point::new(10.0, 10.0),
            button: super::PointerButton::Primary,
            phase: super::PointerPhase::Down,
            id: super::event::PointerId::PRIMARY,
            click_count: 0,
            shift: false,
            alt: false,
            ctrl: false,
            meta: false,
        },
    );
    assert_eq!(
        router.focused(),
        Some(run),
        "an empty field is still a field: the press focuses it"
    );
    assert!(handle.has("focused"), "and its box rings (focus-within)");
    let span = arena
        .get(run)
        .kind
        .primitive()
        .and_then(|p| p.selected_span(&arena.get(run).state));
    assert_eq!(
        span.map(|s| (s.anchor, s.focus)),
        Some((0, 0)),
        "the caret collapsed at the field's start"
    );
}
