// Responsibility: Proof that a box placed on the window is *where it says* — in absolute coordinates,
// not only in the parent-relative field — and that the box an inside-the-window popup draws itself in
// is placed, sized and measured by the ordinary pass.

use super::engine::layout_node_full;
use super::imports::*;
use super::LayoutResult;

const WINDOW: (f32, f32) = (400.0, 300.0);

/// A box, with the fields the callers below set.
fn node(style: impl FnOnce(&mut NodeStyle)) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    style(&mut node.style);
    node
}

/// A `fixed` box stating where it sits, sized.
fn fixed(left: f32, top: f32, w: f32, h: f32) -> LayoutNode {
    node(|style| {
        style.position = Position::Fixed;
        style.width = Size::Fixed(w);
        style.height = Size::Fixed(h);
        style.insets.left = Some(Coord::stated(left));
        style.insets.top = Some(Coord::stated(top));
    })
}

/// The regression this file was written to catch: a toast pinned to the window reported an absolute
/// rect twice as far from the corner as it was drawn, because the fixed branch of the placement pass
/// hands its child the origin the child already occupies, and the absolute-rect arithmetic added the
/// parent-relative rect on top of it. Everything that reads geometry — hit testing, damage,
/// `Boundary::Box`, the inspector — reads that number, so a toast was clickable half a screen away.
#[test]
fn a_fixed_box_is_where_its_insets_say_in_absolute_coordinates() {
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let page = arena.insert(node(|style| {
        style.width = Size::Fixed(400.0);
        style.height = Size::Fixed(200.0);
    }));
    let toast = arena.insert(fixed(10.0, 20.0, 100.0, 40.0));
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
        ResolvedRect::new(10.0, 20.0, 100.0, 40.0),
        "the box the insets state, in the space the window is in"
    );
    assert_eq!(
        arena.get(toast).resolved_rect,
        ResolvedRect::new(10.0, 20.0, 100.0, 40.0),
        "and its parent-relative field, which the page's own origin does not move"
    );
}

/// A popup's own box and the two things it holds: `fixed` at its anchor, the stated size, and — the
/// part nothing measured before — a content box that is laid out inside it, and a backdrop that fills
/// the window rather than the 240×180 box it is written in.
fn popup() -> (TreeArena, NodeId, NodeId, NodeId) {
    let marker = node(|style| {
        style.position = Position::Fixed;
        style.is_overlay = true;
        style.width = Size::Fixed(240.0);
        style.height = Size::Fixed(180.0);
        style.insets.left = Some(Coord::stated(40.0));
        style.insets.top = Some(Coord::stated(44.0));
    });
    let backdrop = node(|style| {
        style.position = Position::Fixed;
        style.width = Size::Fill { weight: 1 };
        style.height = Size::Fill { weight: 1 };
        style.insets.left = Some(Coord::stated(0.0));
        style.insets.top = Some(Coord::stated(0.0));
        // Under its own menu, above the page — see `popup_overlay::backdrop`.
        style.z_index = ZIndex::new(-1);
    });
    let content = node(|style| {
        style.width = Size::Fill { weight: 1 };
        style.height = Size::Fill { weight: 1 };
    });
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let marker_id = arena.insert(marker);
    let backdrop_id = arena.insert(backdrop);
    let content_id = arena.insert(content);
    arena.set_children(marker_id, vec![backdrop_id, content_id]);
    arena.set_children(root, vec![marker_id]);
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(WINDOW.0, WINDOW.1),
        &mut result,
        Point::ZERO,
    );
    (arena, marker_id, backdrop_id, content_id)
}

/// The anchor arithmetic is arithmetic until the pass runs it: the box it describes is a real rect, at
/// the place the anchor and the side put it, at the size the author stated.
#[test]
fn the_popup_box_lands_at_its_anchor_at_its_stated_size() {
    let (arena, marker, _, _) = popup();
    assert_eq!(
        arena.get(marker).absolute_rect,
        ResolvedRect::new(40.0, 44.0, 240.0, 180.0),
        "below a trigger at (40, 16) with height 28, and 240×180 as stated"
    );
}

/// The content is a child of that box, so it is measured inside it. Without this the tag would draw a
/// correctly placed rectangle holding nothing.
#[test]
fn the_content_is_measured_inside_the_popup_box() {
    let (arena, marker, _, content) = popup();
    assert_eq!(
        arena.get(content).resolved_rect,
        ResolvedRect::new(0.0, 0.0, 240.0, 180.0),
        "a `fill` child of the popup's box is the box"
    );
    assert_eq!(
        arena.get(content).absolute_rect,
        arena.get(marker).absolute_rect,
        "and it is drawn over it, not beside it"
    );
}

/// The backdrop is placed against the window and fills it — which is the whole of "a press anywhere
/// else lands on it". A `fixed` box measures against the window, not its parent, so the 240×180 popup
/// it is nested in does not shrink it to a quarter of the screen.
#[test]
fn the_backdrop_fills_the_window_rather_than_the_popup() {
    let (arena, _, backdrop, _) = popup();
    assert_eq!(
        arena.get(backdrop).absolute_rect,
        ResolvedRect::new(0.0, 0.0, WINDOW.0, WINDOW.1),
        "the whole window, at its origin"
    );
    assert_eq!(
        arena.get(backdrop).resolved_rect,
        ResolvedRect::new(-40.0, -44.0, WINDOW.0, WINDOW.1),
        "parent-relative, which is why the absolute rect is the number every reader uses"
    );
}

/// The tree the two hit probes share: one popup, laid out, plus its root.
struct Mounted {
    arena: TreeArena,
    root: NodeId,
    marker: NodeId,
    backdrop: NodeId,
    content: NodeId,
}

fn mounted() -> Mounted {
    let (arena, marker, backdrop, content) = popup();
    let root = arena.parent(marker).expect("the popup sits in the root");
    Mounted {
        arena,
        root,
        marker,
        backdrop,
        content,
    }
}

impl Mounted {
    /// The chain at a point, topmost first — what the router turns into a press target by walking
    /// until it reaches a node that absorbs (`absorbs`): the backdrop declares a handler, so it does.
    fn chain_at(&self, point: Point) -> Vec<NodeId> {
        hit_chain(&self.arena, self.root, point)
            .into_iter()
            .map(|hit| hit.id)
            .collect()
    }
}

/// A press that misses the menu has to *land* on the backdrop — the handler existing is not the claim,
/// being under the pointer is. This is the one thing the overlay's dismissal depends on that no style
/// probe can answer.
#[test]
fn a_press_outside_the_menu_lands_on_the_backdrop() {
    let page = mounted();
    // Well outside the popup's 40..280 × 44..224 box, inside the window.
    let chain = page.chain_at(Point::new(350.0, 250.0));
    assert_eq!(
        chain.first(),
        Some(&page.backdrop),
        "the topmost thing under a press that misses the menu is the box that dismisses it"
    );
    assert!(!chain.contains(&page.marker), "and not the popup's own box");
}

/// A press *on* the menu reaches the menu: the content is painted over the backdrop, so it is tested
/// first and the dismissal never runs there. Without the ordering the two would fight.
#[test]
fn a_press_on_the_menu_reaches_the_menu_first() {
    let page = mounted();
    let chain = page.chain_at(Point::new(60.0, 60.0));
    assert_eq!(
        chain.first(),
        Some(&page.content),
        "the content is above the backdrop"
    );
    // Not merely later in the chain: absent from it. The chain is the path to the *topmost* hit, so a
    // backdrop under the content is not on it — which is exactly the contract, because a target is read
    // off the head of the chain. Under-order rather than document order is what makes this true; the
    // previous version of this box sat in the stacking walk's `above` bucket and swallowed the press,
    // so clicking a menu item dismissed the menu instead of activating it.
    assert!(
        !chain.contains(&page.backdrop),
        "a press on the menu must not reach the box that dismisses it"
    );
}
