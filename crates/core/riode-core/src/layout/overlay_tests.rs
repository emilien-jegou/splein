// Responsibility: Proof that a box placed on the window is *where it says* — in absolute coordinates,
// not only in the parent-relative field — and that the box an inside-the-window popup draws itself in
// is placed, sized, measured and reachable where it is drawn.

use super::super::dsl::popup_overlay::probe;
use super::engine::layout_node_full;
use super::imports::*;
use super::LayoutResult;

const WINDOW: (f32, f32) = (400.0, 300.0);

/// The regression this file was written to catch: a toast pinned to the window reported an absolute
/// rect twice as far from the corner as it was drawn, because the fixed branch of the placement pass
/// hands its child the origin the child already occupies, and the absolute-rect arithmetic added the
/// parent-relative rect on top of it.
#[test]
fn a_fixed_box_is_where_its_insets_say_in_absolute_coordinates() {
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let page = arena.insert(LayoutNode::new(NodeKind::Group));
    let mut toast = LayoutNode::new(NodeKind::Group);
    toast.style.position = Position::Fixed;
    toast.style.width = Size::Fixed(100.0);
    toast.style.height = Size::Fixed(40.0);
    toast.style.insets.left = Some(Coord::stated(10.0));
    toast.style.insets.top = Some(Coord::stated(20.0));
    let toast = arena.insert(toast);
    arena.set_children(page, vec![toast]);
    arena.set_children(root, vec![page]);
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(WINDOW.0, WINDOW.1),
        &mut result,
        Point::ZERO,
    );
    assert_eq!(
        arena.get(toast).absolute_rect,
        ResolvedRect::builder()
            .x(10.0)
            .y(20.0)
            .width(100.0)
            .height(40.0)
            .build(),
        "the box the insets state, in the space the window is in"
    );
    assert_eq!(
        arena.get(toast).resolved_rect,
        ResolvedRect::builder()
            .x(10.0)
            .y(20.0)
            .width(100.0)
            .height(40.0)
            .build(),
        "and its parent-relative field, which the page's own origin does not move"
    );
}

/// The menu, laid out: the tree is the one `dsl::popup` reconciles, not a description of it, because a
/// probe that restates the fields it expects is a probe that agrees with itself — the shape that let a
/// backdrop sit on top of its own menu for two commits.
fn placed() -> probe::Window {
    let mut window = probe::menu();
    window.arena.window = WINDOW;
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut window.arena,
        window.root,
        Constraints::tight(WINDOW.0, WINDOW.1),
        &mut result,
        Point::ZERO,
    );
    window
}

/// The anchor arithmetic is arithmetic until the pass runs it: the box it describes is a real rect, at
/// the place the anchor and the side put it, at the size the author stated.
#[test]
fn the_popup_box_lands_at_its_anchor_at_its_stated_size() {
    let window = placed();
    assert_eq!(
        window.arena.get(window.marker).absolute_rect,
        ResolvedRect::builder()
            .x(40.0)
            .y(44.0)
            .width(240.0)
            .height(180.0)
            .build(),
        "below a trigger at (40, 16) with height 28, and 240×180 as stated"
    );
}

/// The content is a child of that box, so it is measured inside it. Without this the tag would draw a
/// correctly placed rectangle holding nothing.
#[test]
fn the_content_is_measured_inside_the_popup_box() {
    let window = placed();
    assert_eq!(
        window.arena.get(window.content).resolved_rect,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(240.0)
            .height(180.0)
            .build(),
        "a `fill` child of the popup's box is the box"
    );
    assert_eq!(
        window.arena.get(window.content).absolute_rect,
        window.arena.get(window.marker).absolute_rect,
        "and it is drawn over it, not beside it"
    );
}

/// The backdrop is placed against the window and fills it — which is the whole of "a press anywhere
/// else lands on it". A `fixed` box measures against the window, not its parent, so the 240×180 popup
/// it is nested in does not shrink it to a quarter of the screen.
#[test]
fn the_backdrop_fills_the_window_rather_than_the_popup() {
    let window = placed();
    let backdrop = window
        .backdrop
        .expect("a dismissible menu carries its backdrop");
    assert_eq!(
        window.arena.get(backdrop).absolute_rect,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WINDOW.0)
            .height(WINDOW.1)
            .build(),
        "the whole window, at its origin"
    );
    assert_eq!(
        window.arena.get(backdrop).resolved_rect,
        ResolvedRect::builder()
            .x(-40.0)
            .y(-44.0)
            .width(WINDOW.0)
            .height(WINDOW.1)
            .build(),
        "parent-relative, which is why the absolute rect is the number every reader uses"
    );
}

/// A press that misses the menu has to *land* on the backdrop — the handler existing is not the claim,
/// being under the pointer is.
#[test]
fn a_press_outside_the_menu_lands_on_the_backdrop() {
    let window = placed();
    let backdrop = window
        .backdrop
        .expect("a dismissible menu carries its backdrop");
    let chain: Vec<NodeId> = hit_chain(&window.arena, window.root, Point::new(350.0, 250.0))
        .into_iter()
        .map(|hit| hit.id)
        .collect();
    assert_eq!(
        chain.first(),
        Some(&backdrop),
        "the topmost thing under a press that misses the menu is the box that dismisses it"
    );
    assert!(
        !chain.contains(&window.marker),
        "and not the popup's own box"
    );
}

/// A press *on* the menu reaches the menu. The chain stops at the topmost hit, so the backdrop being
/// reachable at all — it covers the window — is exactly what must not happen here.
#[test]
fn a_press_on_the_menu_reaches_the_menu_first() {
    let window = placed();
    let backdrop = window
        .backdrop
        .expect("a dismissible menu carries its backdrop");
    let chain: Vec<NodeId> = hit_chain(&window.arena, window.root, Point::new(60.0, 60.0))
        .into_iter()
        .map(|hit| hit.id)
        .collect();
    assert_eq!(
        chain.first(),
        Some(&window.content),
        "the content is above the backdrop"
    );
    assert!(
        !chain.contains(&backdrop),
        "a press on the menu must not reach the box that dismisses it"
    );
}
