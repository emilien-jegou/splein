// Responsibility: Proof that a world placement lands where the `f32` spelling did, and that a plane's
// rebase is what keeps a coordinate at world 10⁸ inside half a pixel.

//! Three claims, and each one is a way the `f64` placement could be a decoration:
//!
//! - a `<node>` at the same point as an `absolute` box with `left`/`top` lands on the same pixels, so
//!   the wide spelling is a widening and not a second convention;
//! - a node at world 10⁸ under a camera that is looking there reads its viewport box within half a
//!   pixel — the claim that needs [`Camera::rebase`], because both halves of the sum are `f32`;
//! - outside a plane there is no camera to rebase against, so the placement keeps only what the box
//!   holds. The number is truncated, and it says so rather than pretending to be exact.

use super::engine::layout_node_full;
use super::imports::*;
use super::LayoutResult;

use crate::dsl::placement::WorldPlacement;
use crate::foundation::{Camera, WorldPoint};

const WINDOW: (f32, f32) = (800.0, 600.0);

/// A plane of the whole window, looking at `camera`.
fn plane_node(camera: Camera) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.style.width = Size::fill();
    node.style.height = Size::fill();
    node.camera = Some(camera);
    node
}

/// A child box of `100 × 40` placed by the world placement.
fn world_child(at: WorldPoint) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.style.position = Position::Absolute;
    node.style.width = Size::Fixed(100.0);
    node.style.height = Size::Fixed(40.0);
    node.style.world = Some(WorldPlacement::of(at));
    node
}

/// A child box of `100 × 40` placed by the inset spelling, which is what the world one must agree with.
fn inset_child(x: f32, y: f32) -> LayoutNode {
    let mut node = LayoutNode::new(NodeKind::Group);
    node.style.position = Position::Absolute;
    node.style.width = Size::Fixed(100.0);
    node.style.height = Size::Fixed(40.0);
    node.style.insets.left = Some(Coord::stated(x));
    node.style.insets.top = Some(Coord::stated(y));
    node
}

/// The plane, with `children` under it, laid out over the window.
fn lay_out(camera: Camera, children: Vec<LayoutNode>) -> (TreeArena, Vec<NodeId>) {
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let plane = arena.insert(plane_node(camera));
    let ids: Vec<NodeId> = children
        .into_iter()
        .map(|child| arena.insert(child))
        .collect();
    arena.set_children(plane, ids.clone());
    arena.set_children(root, vec![plane]);
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(WINDOW.0, WINDOW.1),
        &mut result,
        Point::ZERO,
    );
    (arena, ids)
}

#[test]
fn a_world_node_lands_where_the_inset_spelling_did() {
    let (arena, ids) = lay_out(
        Camera::IDENTITY,
        vec![
            inset_child(120.0, 40.0),
            world_child(WorldPoint::new(120.0, 40.0)),
        ],
    );
    let (inset, world) = (ids[0], ids[1]);

    assert_eq!(
        arena.get(world).resolved_rect,
        arena.get(inset).resolved_rect,
        "the wide spelling placed the box elsewhere than `left`/`top` did"
    );
    assert_eq!(
        arena.node_absolute_layout_rect(world),
        arena.node_absolute_layout_rect(inset),
        "and it does not project to the same pixels"
    );
}

#[test]
fn a_node_at_world_1e8_lands_within_half_a_pixel() {
    // The camera is looking at the document, not at the origin: this is the case where the `f32`
    // spelling is eight units out, so the assertion is a real measurement and not a rounding of one.
    let camera = Camera::IDENTITY
        .with_origin(WorldPoint::new(1e8, 1e8))
        .with_zoom(2.0);
    let (arena, ids) = lay_out(
        camera,
        vec![world_child(WorldPoint::new(1e8 + 300.0, 1e8 + 200.0))],
    );

    let rect = arena.node_absolute_layout_rect(ids[0]);
    assert!(
        (rect.x - 600.0).abs() < 0.5 && (rect.y - 400.0).abs() < 0.5,
        "a node 300×200 into a 2× plane landed at ({}, {}), not (600, 400)",
        rect.x,
        rect.y
    );
    // The 100×40 box is projected by the same 2× camera, which is what makes the pair below one
    // measurement of the whole chain rather than of its placement half.
    assert_eq!((rect.width, rect.height), (200.0, 80.0));
}

#[test]
fn a_node_outside_a_plane_keeps_what_the_box_holds() {
    // No camera, so nothing to rebase against: the placement is spent where it is read, and the
    // answer is the honest truncation rather than a claim of world precision.
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let child = arena.insert(world_child(WorldPoint::new(300.0, 40.0)));
    arena.set_children(root, vec![child]);
    let mut result = LayoutResult::default();
    layout_node_full(
        &mut arena,
        root,
        Constraints::tight(WINDOW.0, WINDOW.1),
        &mut result,
        Point::ZERO,
    );

    assert_eq!(arena.get(child).resolved_rect.x, 300.0);
    assert_eq!(arena.get(child).resolved_rect.y, 40.0);
}
