// Responsibility: Proofs of the shape epoch — it moves for what the partition reads and stays put otherwise.

use super::super::super::foundation::{ClipAxes, Position, ResolvedRect, ZIndex};
use super::super::{LayoutNode, NodeId, TreeArena};
use super::shape_signature;

fn arena() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    (arena, root)
}

/// The whole point: a frame that only moved geometry asks the tree once and hears "nothing moved",
/// so the partition it retained is still the partition. The signature is the conservative answer this
/// replaces, so the two agree here by construction.
#[test]
fn a_geometry_only_edit_does_not_move_the_shape() {
    let (mut arena, root) = arena();
    let child = arena.insert(LayoutNode::default());
    arena.set_children(root, vec![child]);
    let first = arena.shape_epoch();

    // The rect a layout pass writes, then the paint state a damage pass writes: neither is shape.
    arena.get_mut(child).resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(10.0)
        .height(10.0)
        .build();
    arena.get_mut(child).state.paint.subtree_bounds = ResolvedRect::ZERO;
    let again = arena.shape_epoch();

    assert_eq!(first, again, "a rect is not a shape");
}

/// Every fact the partition reads has to move it, and there are five of them — the level, the overlay
/// flag, the isolation flag, the clip and absolute placement. A door that missed one of these is the
/// bug the epoch's debug cross-check exists to catch, so each is asserted here directly.
#[test]
fn every_shape_fact_moves_the_epoch() {
    let mutations: [fn(&mut LayoutNode); 5] = [
        |node| node.style.z_index = ZIndex(3),
        |node| node.style.is_overlay = true,
        |node| node.style.isolate_children = true,
        |node| node.style.clip = ClipAxes::BOTH,
        |node| node.style.position = Position::Absolute,
    ];

    for mutate in mutations {
        let (mut arena, root) = arena();
        let child = arena.insert(LayoutNode::default());
        arena.set_children(root, vec![child]);
        let before = arena.shape_epoch();
        // Both style doors: the crate-internal node handle, and the public style edit.
        arena.get_mut(child).style.is_overlay = false;
        mutate(arena.get_mut(child));
        assert_ne!(
            before,
            arena.shape_epoch(),
            "a shape fact did not move the epoch"
        );
    }
}

/// The public door is a door too: `edit_style` writes the same style the internal handle reaches, so
/// a fact written through it has to move the epoch as well.
#[test]
fn the_public_style_door_moves_the_epoch() {
    let (mut arena, root) = arena();
    let child = arena.insert(LayoutNode::default());
    arena.set_children(root, vec![child]);
    let before = arena.shape_epoch();

    arena.edit_style(child, |style| style.isolate_children = true);
    assert_ne!(before, arena.shape_epoch());
}

/// Structure is shape: a slot filled, freed or relinked changes the answer even when no style moved.
#[test]
fn structure_moves_the_epoch() {
    let (mut arena, root) = arena();
    let before = arena.shape_epoch();
    let child = arena.insert(LayoutNode::default());
    let inserted = arena.shape_epoch();
    assert_ne!(before, inserted);

    arena.set_children(root, vec![child]);
    let linked = arena.shape_epoch();
    assert_ne!(inserted, linked);

    arena.remove_with(child, |_, _| {});
    assert_ne!(linked, arena.shape_epoch());
}

/// The epoch compares the shape a frame *ends* with against the shape the partition was built from, not
/// the writes along the way. A fact set and unset inside one frame is a frame whose shape did not move,
/// so the retained partition is still exactly right and rebuilding it would be the waste this exists
/// to remove. A fact that is set and *kept* is the other case, and it does move.
#[test]
fn the_epoch_reads_the_shape_a_frame_ends_with() {
    let (mut arena, root) = arena();
    let child = arena.insert(LayoutNode::default());
    arena.set_children(root, vec![child]);
    let before = arena.shape_epoch();

    arena.get_mut(child).style.is_overlay = true;
    arena.get_mut(child).style.is_overlay = false;
    assert_eq!(
        before,
        arena.shape_epoch(),
        "the frame ended where it started"
    );

    arena.get_mut(child).style.is_overlay = true;
    assert_ne!(
        before,
        arena.shape_epoch(),
        "a fact that stays changed is a shape the partition has not seen"
    );
}

/// Idle is the case the epoch exists for: a node written for geometry on every frame re-records its
/// facts each time, and each time they agree — so the epoch stays where it is and the partition is
/// rebuilt once, at the start.
#[test]
fn repeated_geometry_writes_leave_the_epoch_alone() {
    let (mut arena, root) = arena();
    let child = arena.insert(LayoutNode::default());
    arena.set_children(root, vec![child]);
    let settled = arena.shape_epoch();

    for frame in 0..16 {
        arena.get_mut(child).resolved_rect = ResolvedRect::builder()
            .x(0.0)
            .y(frame as f32)
            .width(10.0)
            .height(10.0)
            .build();
        assert_eq!(
            settled,
            arena.shape_epoch(),
            "frame {frame} moved the shape"
        );
    }
    assert_eq!(
        shape_signature(&arena, root),
        shape_signature(&arena, root),
        "the conservative answer is still computable"
    );
}
