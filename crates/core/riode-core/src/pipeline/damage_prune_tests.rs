// Responsibility: Proof that the damage walk skips exactly the subtrees that cannot have changed.

//! The walk's prune is the one place in the damage pass where being wrong costs a *picture* rather
//! than a frame: a box that moved and was skipped keeps the pixels it left behind, and a box that
//! grew keeps a culling bound that no longer reaches it. Every test here is therefore about the
//! boundary between "skipped" and "visited", asserted from both sides — the subtree that must be
//! skipped, and the one that must not, in the same frame.
//!
//! The frames are the pass's own two kinds: the first banks every box's painted bounds (nothing has
//! been painted, so nothing can be skipped), and every frame after it is a difference against what
//! the first one committed.

use super::super::imports::*;
use super::{DamageOptions, DamagePlan};

/// A page of `rows` cards, each a group holding `per_card` boxes: the shape the walk's interior is
/// made of, and the shape a flat list is not.
struct Page {
    arena: TreeArena,
    root: NodeId,
    cards: Vec<NodeId>,
    boxes: Vec<Vec<NodeId>>,
}

impl Page {
    /// Every node in the page, `root` and cards and boxes.
    fn node_count(&self) -> usize {
        1 + self.cards.len() + self.cards.len() * self.boxes[0].len()
    }
}

/// A box at a fixed place, sized so that no two of them overlap: overlap would let one card's
/// repaint cover another's and hide the very skip this file is asserting.
fn boxed(x: f32, y: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(100.0)
        .height(20.0)
        .build();
    node
}

/// A page of `cards` groups, each holding `per_card` boxes stacked under it.
fn page(cards: usize, per_card: usize) -> Page {
    let mut arena = TreeArena::new();
    arena.window = (800.0, 600.0);
    let root = arena.insert(boxed(0.0, 0.0));
    let mut card_ids = Vec::new();
    let mut box_ids = Vec::new();
    for card in 0..cards {
        let card_id = arena.insert(boxed(0.0, (card * 100) as f32));
        let boxes = (0..per_card)
            .map(|row| arena.insert(boxed(6.0, (row * 24) as f32)))
            .collect::<Vec<_>>();
        arena.set_children(card_id, boxes.clone());
        box_ids.push(boxes);
        card_ids.push(card_id);
    }
    arena.set_children(root, card_ids.clone());
    Page {
        arena,
        root,
        cards: card_ids,
        boxes: box_ids,
    }
}

impl Page {
    /// Runs one frame of the laid-out path, returning the plan and the nodes the walk entered.
    fn frame(&mut self, dirty: &[NodeId]) -> (DamagePlan, usize) {
        let plan = DamagePlan::compute(
            &mut self.arena,
            self.root,
            Vec::new(),
            dirty,
            DamageOptions {
                laid_out: true,
                scale_factor: 1.0,
            },
        );
        let visited = plan.visited_nodes;
        (plan, visited)
    }
}

/// Some damage rect covers `area`, so a frame that repaints what it is told puts it back.
fn covers(rects: &[ResolvedRect], area: ResolvedRect) -> bool {
    rects.iter().any(|rect| {
        rect.x <= area.x
            && rect.y <= area.y
            && rect.x + rect.width >= area.x + area.width
            && rect.y + rect.height >= area.y + area.height
    })
}

/// Nothing changed, so nothing is repainted — and the walk proves it at the root, one visit for the
/// whole document. The frame before this one is what makes it possible: it committed the bounds.
#[test]
fn a_frame_that_changed_nothing_repaints_nothing() {
    let mut page = page(4, 3);
    let (first, banked) = page.frame(&[]);
    assert_eq!(
        banked,
        page.node_count(),
        "the first frame banked nothing, so it must walk every node",
    );
    assert!(
        !first.region.rects().is_empty(),
        "with no committed bounds every box is new to the framebuffer",
    );

    let (second, visited) = page.frame(&[]);
    assert_eq!(visited, 1, "the root's own aggregate answers for the document");
    assert!(
        second.region.rects().is_empty(),
        "damage for a frame that moved nothing: {:?}",
        second.region.rects(),
    );
}

/// One box moves inside one card. Its card and the root cannot be skipped — the move was reported
/// to them — but the untouched boxes beside it, and the three cards beside the card, can.
#[test]
fn a_moved_box_repaints_its_own_card_and_nothing_else() {
    let mut page = page(4, 3);
    page.frame(&[]);
    let moved = page.boxes[1][2];
    let before = super::absolute_box(&page.arena, moved);
    let local = page.arena.get(moved).resolved_rect;
    page.arena.set_resolved_rect(
        moved,
        ResolvedRect::builder()
            .x(local.x + 40.0)
            .y(local.y)
            .width(local.width)
            .height(local.height)
            .build(),
    );
    let after = super::absolute_box(&page.arena, moved);

    let (plan, visited) = page.frame(&[]);
    assert_eq!(
        visited, 8,
        "root, four cards, and the three boxes of the card that moved: {} nodes exist",
        page.node_count(),
    );
    assert!(
        covers(plan.region.rects(), before),
        "where the box was is still its pixels to clear",
    );
    assert!(
        covers(plan.region.rects(), after),
        "and where it is now is nobody else's",
    );
}

/// A paint-only write moves no box, so no rect witness can see it. The flags can, and this is the
/// frame that proves the two tests are not the same test: the walked subtree is repainted, the
/// sibling subtree is not.
#[test]
fn a_paint_write_is_painted_even_though_nothing_moved() {
    let mut page = page(2, 2);
    page.frame(&[]);
    let repainted = page.boxes[0][1];
    page.arena.mark_dirty(repainted, DirtyFlags::PAINT);

    let (plan, visited) = page.frame(&[repainted]);
    let box_rect = super::absolute_box(&page.arena, repainted);
    assert!(
        covers(plan.region.rects(), box_rect),
        "a fill swap moves nothing and repaints everything in the box",
    );
    assert_eq!(
        visited, 5,
        "root, both cards, and the two boxes of the card that repainted",
    );
}

/// A rendered-glyph cache is keyed on the clip, and so is a chunk's replay: a subtree whose clip
/// changed has every pixel the same and every visible extent different, so it cannot be skipped
/// even though nothing in it moved.
#[test]
fn a_box_whose_clip_changed_is_repainted() {
    let mut page = page(2, 2);
    page.frame(&[]);
    let clipped = page.boxes[0][0];
    page.arena
        .edit_style(clipped, |style| style.clip = crate::foundation::ClipAxes::BOTH);
    page.arena.mark_dirty(clipped, DirtyFlags::PAINT);

    let (plan, visited) = page.frame(&[clipped]);
    let box_rect = super::absolute_box(&page.arena, clipped);
    assert!(
        covers(plan.region.rects(), box_rect),
        "the box gained a clip, so what it shows and what bounds it both changed",
    );
    assert_eq!(visited, 5);
}

/// The tripwire, asserted rather than trusted: a geometry write that bypasses the door leaves every
/// ancestor settled, so the walk prunes over a box that moved — and the debug cross-check names it
/// instead of the frame quietly drawing it in the wrong place.
#[test]
#[should_panic(expected = "damage pruned a box that moved")]
fn a_rect_written_behind_the_door_fails_the_pruned_walk() {
    let mut page = page(2, 2);
    page.frame(&[]);
    let sneaked = page.boxes[0][0];
    let before = page.arena.get(sneaked).resolved_rect;
    page.arena.get_mut(sneaked).resolved_rect = ResolvedRect::builder()
        .x(before.x + 12.0)
        .y(before.y)
        .width(before.width)
        .height(before.height)
        .build();
    page.frame(&[]);
}
