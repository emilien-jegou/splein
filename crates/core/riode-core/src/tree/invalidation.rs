// Single responsibility: Invalidation propagation algorithms accounting for Stretch dependencies.

use crate::tree::arena::TreeArena;
use crate::tree::flags::DirtyFlags;
use crate::tree::id::NodeId;

/// Marks a node dirty and propagates upward intrinsic measurements to containing layout boundaries.
pub fn mark_node_dirty(arena: &mut TreeArena, node_id: NodeId, flags: DirtyFlags) {
    if !arena.is_valid(node_id) {
        return;
    }
    // `INTERACTION` is not a pixel fact: it says the node's hit-testing or cursor changed, which no
    // pass re-emits and no damage rectangle describes. A mark that carries nothing else therefore
    // stays on its own node — lifting it would arm `SUBTREE_DIRTY` on a whole ancestor chain and put
    // the node in front of the damage walk, which then expects a re-emit that never comes
    // (`examples/draw`: a hover left a node `SUBTREE|INTERACTION` while every ancestor had been
    // cleared, and the walk failed the frame on the pruned parent above it).
    let visual = flags & !DirtyFlags::INTERACTION;
    if visual.is_empty() {
        arena.get_mut(node_id).state.core.dirty.insert(flags);
        return;
    }
    arena
        .get_mut(node_id)
        .state
        .core
        .dirty
        .insert(flags | DirtyFlags::SUBTREE_DIRTY | DirtyFlags::CONTENT_DIRTY);
    // Every mark feeds the frame commit, not just subscriber-driven ones:
    // input and engine writes bypass the reactive drains, and without this
    // their nodes would never reach the damage plan. `commit_frame` dedups.
    arena.dirty_outbox.push((node_id, flags));

    lift_subtree_dirty(arena, node_id);

    if flags.contains(DirtyFlags::MEASURE) {
        arena.get_mut(node_id).state.core.cache.clear();
        propagate_upward(arena, node_id);
    } else if flags.contains(DirtyFlags::LAYOUT) {
        arena.get_mut(node_id).state.core.cache.clear_layout();
    }

    lift_content_dirty(arena, node_id);
}

/// Marks every ancestor of `node_id` as carrying dirt, stopping at the first one that already says so.
///
/// This loop *is* the invariant the damage walk rests on: an ancestor with a dirty descendant carries
/// `SUBTREE_DIRTY`, so a subtree that prunes is one whose whole interior is settled. A mark
/// establishes it for the ancestors a node has **at that moment**, and a node gets ancestors later
/// too — a subtree is built detached and attached afterwards, and presence marks a leaver on its way
/// out, before the reconcile has decided where it lands. Those new ancestors were never told, so the
/// attach door calls this: `TreeArena::set_children` is the one place that rewrites a parent link, and
/// a child arriving dirty arms every node above it.
pub(crate) fn lift_subtree_dirty(arena: &mut TreeArena, node_id: NodeId) {
    let mut curr = node_id;
    while let Some(parent) = arena.parent(curr) {
        let p = arena.get_mut(parent);
        if p.state.core.dirty.contains(DirtyFlags::SUBTREE_DIRTY) {
            break;
        }
        p.state.core.dirty.insert(DirtyFlags::SUBTREE_DIRTY);
        curr = parent;
    }
}

/// Lifts the content mark to the one chunk root whose stream the change reaches.
///
/// The walk above answers damage's question and cannot answer compile's. `SUBTREE_DIRTY` means
/// "something in this subtree changed", so every ancestor carries it; a chunk's stream, though, is
/// closed against its child chunks — a change inside one moves no command of the parent's — so the
/// only node that has to re-emit is the chunk root that carries the changed node's own commands.
///
/// That node is `SceneState::chunk_owner`, stamped by the partition because the boundary rule (with
/// its sibling and band conditions) is not something a mark can re-derive on the hottest path in the
/// engine. When the map cannot be trusted — a tree nobody has partitioned yet, or a shape that moved
/// since it was stamped — the mark lifts to the root instead, which is what every mark did before
/// this flag existed: a whole page re-baking is the conservative answer, and never a wrong one.
fn lift_content_dirty(arena: &mut TreeArena, node_id: NodeId) {
    match arena.chunk_owner(node_id) {
        Some(owner) => {
            arena
                .state_mut(owner)
                .core
                .dirty
                .insert(DirtyFlags::CONTENT_DIRTY);
        }
        None => {
            let mut current = node_id;
            while let Some(parent) = arena.parent(current) {
                if arena
                    .get(parent)
                    .state
                    .core
                    .dirty
                    .contains(DirtyFlags::CONTENT_DIRTY)
                {
                    break;
                }
                arena
                    .state_mut(parent)
                    .core
                    .dirty
                    .insert(DirtyFlags::CONTENT_DIRTY);
                current = parent;
            }
        }
    }
}

/// Traverses upward from a mutated node, invalidating ancestor flex layouts.
fn propagate_upward(arena: &mut TreeArena, node_id: NodeId) {
    let mut current = node_id;
    while let Some(parent) = arena.parent(current) {
        let is_boundary = arena.get(parent).is_layout_boundary();
        let is_fit = {
            let p = arena.get(parent);
            p.style.width.measures_content() || p.style.height.measures_content()
        };

        let p_mut = arena.get_mut(parent);
        p_mut
            .state
            .core
            .dirty
            .insert(DirtyFlags::LAYOUT | DirtyFlags::SUBTREE_DIRTY);
        p_mut.state.core.cache.clear_layout();
        // Min-content floors depend on descendants even when the ancestor has a definite size.
        p_mut.state.core.cache.clear_min_sizes();

        if is_boundary {
            break;
        }

        if is_fit {
            p_mut.state.core.dirty.insert(DirtyFlags::MEASURE);
            p_mut.state.core.cache.clear_intrinsic();
            current = parent;
        } else {
            break;
        }
    }
}
