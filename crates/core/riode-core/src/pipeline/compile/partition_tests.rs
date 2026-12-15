// Responsibility: Holds the retained partition to the recursive walk it replaced, over random trees
// and the edits that make it rebuild.

use super::super::imports::*;
use super::super::stacking::build_stacking_tree;
use super::*;

/// A deterministic stand-in for randomness: a 64-bit LCG, so a failing case reproduces.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as u32
    }

    fn chance(&mut self, one_in: u32) -> bool {
        self.next() % one_in == 0
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.next() % bound.max(1)
    }
}

/// A tree with random nesting, styles and geometry — both the shapes the walk's decision reads
/// and the ones it only places.
fn random_tree(dice: &mut Dice, count: usize) -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    let mut live = vec![root];
    for index in 0..count {
        let mut node = LayoutNode::default();
        node.resolved_rect = ResolvedRect::builder()
            .x(dice.below(400) as f32)
            .y(dice.below(400) as f32)
            .width(10.0 + dice.below(90) as f32)
            .height(10.0 + dice.below(90) as f32)
            .build();
        if dice.chance(6) {
            node.style.z_index = ZIndex::new(dice.below(7) as i32 - 3);
        }
        if dice.chance(9) {
            node.style.is_overlay = true;
        }
        if dice.chance(7) {
            node.style.isolate_children = true;
        }
        if dice.chance(8) {
            node.style.clip = crate::foundation::ClipAxes::BOTH;
        }
        if dice.chance(9) {
            node.style.position = crate::foundation::Position::Absolute;
        }
        // The content-chunk boundary's shape: a size the box does not read from its content, which is
        // what makes a subtree bakeable on its own. Without this the agreement test would only ever
        // exercise the window boundaries, and the rule this file exists to hold would go uncovered.
        if dice.chance(3) {
            node.style.width = crate::foundation::Size::Fill { weight: 1 };
        }
        if dice.chance(4) {
            node.style.height = crate::foundation::Size::Fixed(10.0 + dice.below(40) as f32);
        }
        // A band over the children, which forbids a boundary beneath it while it stays in-pass.
        if dice.chance(11) {
            node.style.paint.after_children = Some(crate::foundation::Chain::default());
        }
        if dice.chance(5) {
            node.transform = Transform::from_translation(
                dice.below(20) as f32 - 10.0,
                dice.below(20) as f32 - 10.0,
            );
        }
        let id = arena.insert(node);
        let parent = live[(index + dice.below(live.len() as u32) as usize) % live.len()];
        let mut children: Vec<NodeId> = arena.each_child(parent).collect();
        children.insert(dice.below(children.len() as u32 + 1) as usize, id);
        arena.set_children(parent, children);
        live.push(id);
    }
    (arena, root)
}

fn same_contexts(expected: &StackingContext, actual: &StackingContext, path: &str) -> bool {
    let same = expected.node_id == actual.node_id
        && expected.z_index == actual.z_index
        && expected.abs_origin == actual.abs_origin
        && expected.inherited_clips == actual.inherited_clips
        && expected.negative_z.len() == actual.negative_z.len()
        && expected.positive_z.len() == actual.positive_z.len();
    if !same {
        eprintln!(
            "{path}: expected node={:?} z={} origin={:?} clips={:?} -/{}/+{} | actual node={:?} z={} origin={:?} clips={:?} -/{}/+{}",
            expected.node_id, expected.z_index, expected.abs_origin, expected.inherited_clips,
            expected.negative_z.len(), expected.positive_z.len(),
            actual.node_id, actual.z_index, actual.abs_origin, actual.inherited_clips,
            actual.negative_z.len(), actual.positive_z.len(),
        );
        return false;
    }
    for (index, (a, b)) in expected
        .negative_z
        .iter()
        .zip(actual.negative_z.iter())
        .enumerate()
    {
        if !same_contexts(a, b, &format!("{path}/neg{index}")) {
            return false;
        }
    }
    for (index, (a, b)) in expected
        .positive_z
        .iter()
        .zip(actual.positive_z.iter())
        .enumerate()
    {
        if !same_contexts(a, b, &format!("{path}/pos{index}")) {
            return false;
        }
    }
    true
}

/// The reference walk's answer for one frame.
fn walked(arena: &TreeArena, root: NodeId) -> (StackingContext, Vec<ResolvedRect>, usize) {
    let mut ctx = StackingContext::new(root, 0, Point::ZERO);
    let mut count = 0usize;
    let mut bounds = Vec::new();
    let clips = InheritedClips::new();
    build_stacking_tree(
        arena,
        root,
        &mut ctx,
        StackFrame {
            parent_tx: arena.get(root).effective_transform(),
            inherited: &clips,
        },
        &mut StackWalk {
            count: &mut count,
            bounds: &mut bounds,
        },
        false,
    );
    (ctx, bounds, count)
}

/// The retained partition's answer for one frame.
fn placed(
    partition: &mut Partition,
    arena: &mut TreeArena,
    root: NodeId,
) -> (StackingContext, Vec<ResolvedRect>, usize) {
    let mut ctx = StackingContext::new(root, 0, Point::ZERO);
    let mut count = 0usize;
    let mut bounds = Vec::new();
    let clips = InheritedClips::new();
    partition.resolve(arena, root);
    partition.place(
        arena,
        &mut ctx,
        StackFrame {
            parent_tx: arena.get(root).effective_transform(),
            inherited: &clips,
        },
        &mut StackWalk {
            count: &mut count,
            bounds: &mut bounds,
        },
    );
    (ctx, bounds, count)
}

fn assert_agrees(arena: &mut TreeArena, root: NodeId, partition: &mut Partition, frame: &str) {
    let (expected, expected_bounds, expected_count) = walked(arena, root);
    let (actual, actual_bounds, actual_count) = placed(partition, arena, root);
    assert!(
        same_contexts(&expected, &actual, "root"),
        "{frame}: the retained partition disagrees with the walk"
    );
    assert_eq!(expected_bounds, actual_bounds, "{frame}: bounds, in order");
    assert_eq!(expected_count, actual_count, "{frame}: context count");
}

/// The whole point of the change: the partition is a cache, and it must answer exactly what the
/// walk answers — before and after the edits that make it rebuild.
#[test]
fn the_retained_partition_matches_the_walk() {
    for seed in 0..32u64 {
        let mut dice = Dice(seed.wrapping_mul(2_654_435_761).wrapping_add(7));
        let (mut arena, root) = random_tree(&mut dice, 60);
        let mut partition = Partition::default();
        assert_agrees(&mut arena, root, &mut partition, "fresh");
        // A second frame with no change: the cached path, and the one every idle frame takes.
        assert_agrees(&mut arena, root, &mut partition, "unchanged");

        // Geometry only: the partition stays cached and must still place correctly.
        let ids: Vec<NodeId> = arena.each_child(root).collect();
        for id in ids.iter().take(3) {
            let mut node_rect = arena.get(*id).resolved_rect;
            node_rect.x += 3.0;
            arena.get_mut(*id).resolved_rect = node_rect;
        }
        assert_agrees(&mut arena, root, &mut partition, "moved");

        // Style: a z-index change rebuilds the partition, and changes the paint layer.
        if let Some(id) = ids.first() {
            arena.edit_style(*id, |style| style.z_index = ZIndex::new(-2));
            assert_agrees(&mut arena, root, &mut partition, "z changed");
        }
        // Style: a clip makes a plain node a chunk root.
        if let Some(id) = ids.last() {
            arena.edit_style(*id, |style| style.clip = crate::foundation::ClipAxes::BOTH);
            assert_agrees(&mut arena, root, &mut partition, "clipped");
        }

        // Structure: a new isolated child joins the tree, and one leaves it.
        let mut extra = LayoutNode::default();
        extra.resolved_rect = ResolvedRect::builder()
            .x(5.0)
            .y(5.0)
            .width(40.0)
            .height(40.0)
            .build();
        extra.style.isolate_children = true;
        let extra_id = arena.insert(extra);
        let mut children: Vec<NodeId> = arena.each_child(root).collect();
        children.push(extra_id);
        arena.set_children(root, children.clone());
        assert_agrees(&mut arena, root, &mut partition, "inserted");

        if let Some(id) = children.iter().rev().nth(1).copied() {
            let kept: Vec<NodeId> = arena
                .each_child(root)
                .filter(|child| *child != id)
                .collect();
            arena.remove_with(id, |_, _| {});
            arena.set_children(root, kept);
            assert_agrees(&mut arena, root, &mut partition, "removed");
        }
    }
}

/// A page of plain cards is more than one chunk now, and the partition says so the same way the walk
/// does. Before the content boundary this page was **one** chunk: a change in one card re-emitted
/// every card.
#[test]
fn a_page_of_cards_partitions_at_the_cards() {
    use crate::foundation::Size;

    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    let mut cards = Vec::new();
    for _ in 0..2 {
        let mut card = LayoutNode::default();
        // `w="fill" h=260`: the shape the layout boundary already recognises.
        card.style.width = Size::Fill { weight: 1 };
        card.style.height = Size::Fixed(260.0);
        let card = arena.insert(card);
        let label = arena.insert(LayoutNode::default());
        arena.set_children(card, vec![label]);
        cards.push(card);
    }
    arena.set_children(root, cards.clone());

    let mut partition = Partition::default();
    let (_, _, count) = placed(&mut partition, &mut arena, root);
    assert_eq!(
        count, 2,
        "each card is its own chunk root, so a change in one card cannot re-walk the other"
    );
    assert_agrees(&mut arena, root, &mut partition, "cards");
}

/// A row of the shape the content boundary recognises (`w="fill" h=20`), placed at `y`, with the
/// paint bounds the damage walk would have written for it.
fn row(arena: &mut TreeArena, y: f32) -> NodeId {
    use crate::foundation::Size;

    let mut node = LayoutNode::default();
    node.style.width = Size::Fill { weight: 1 };
    node.style.height = Size::Fixed(20.0);
    node.resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(y)
        .width(100.0)
        .height(20.0)
        .build();
    let id = arena.insert(node);
    let text = arena.insert(LayoutNode::default());
    arena.set_children(id, vec![text]);
    let rect = arena.get(id).resolved_rect;
    arena.get_mut(id).state.paint.subtree_bounds = rect;
    id
}

/// The window these tests place against: `x=0 y=0 w=100 h=100`, so `y=0` is on screen and `y=900`
/// is not.
fn viewport() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build()
}

/// A root the viewport cannot see is not placed, so nothing below it is compiled. That is the whole
/// win: a page of 8 000 rows costs the rows on screen.
#[test]
fn a_root_the_viewport_cannot_see_is_not_placed() {
    use super::super::retention::RetentionLog;

    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    let visible = row(&mut arena, 0.0);
    let hidden = row(&mut arena, 900.0);
    arena.set_children(root, vec![visible, hidden]);

    let mut partition = Partition::default();
    partition.resolve(&mut arena, root);
    let mut retention = RetentionLog::default();
    assert_eq!(
        partition.cull(&mut arena, viewport(), &mut retention),
        1,
        "the row at y=900 is outside the window"
    );

    let (ctx, _, count) = placed(&mut partition, &mut arena, root);
    assert_eq!(count, 1, "one root placed, so one context walked");
    assert_eq!(
        ctx.positive_z.first().map(|child| child.node_id),
        Some(visible),
        "the root left standing is the one on screen"
    );
}

/// The release that goes with the cull, and why it is not tidiness: `SUBTREE_DIRTY` is cleared by the
/// frames in between, so a node that changed while hidden would replay its old chunk the moment the
/// viewport reached it again. An unchanged node keeps its chunk and replays.
#[test]
fn a_culled_root_loses_its_chunk_only_if_it_changed() {
    use super::super::retention::RetentionLog;

    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    let settled = row(&mut arena, 900.0);
    let changed = row(&mut arena, 1_000.0);
    arena.set_children(root, vec![settled, changed]);
    for id in [settled, changed] {
        let bounds = arena.get(id).resolved_rect;
        let chunk = SceneChunk::new(bounds, Point::ZERO);
        arena.get_mut(id).state.scene.retained_chunk = Some(chunk);
    }
    arena
        .get_mut(changed)
        .state
        .core
        .dirty
        .insert(DirtyFlags::PAINT);

    let mut partition = Partition::default();
    partition.resolve(&mut arena, root);
    let mut retention = RetentionLog::default();
    assert_eq!(partition.cull(&mut arena, viewport(), &mut retention), 2);

    assert!(
        arena.get(settled).state.scene.retained_chunk.is_some(),
        "an unchanged hidden chunk is what a reveal replays"
    );
    assert!(
        arena.get(changed).state.scene.retained_chunk.is_none(),
        "a hidden chunk from before the change must not survive to be replayed"
    );
}

/// A second placement on the same partition answers exactly what the first one did.
///
/// The buffers placement fills are retained with the partition now, which is only safe because every
/// one of them is cleared before it is filled: a frame that read the last frame's roots would place a
/// culled root from stale state, and this is the shape that would catch it — the same tree, place
/// twice, compare.
#[test]
fn placing_twice_over_one_partition_answers_the_same_frame() {
    let mut dice = Dice(0x5eed);
    let (mut arena, root) = random_tree(&mut dice, 96);
    let mut partition = Partition::default();
    let (first, first_bounds, first_count) = placed(&mut partition, &mut arena, root);
    let (second, second_bounds, second_count) = placed(&mut partition, &mut arena, root);
    assert_eq!(first_count, second_count, "the roots placed, twice");
    assert_eq!(first_bounds, second_bounds, "the bounds, twice");
    assert!(
        same_contexts(&first, &second, "second placement"),
        "the second placement has to describe the same frame as the first"
    );
}
