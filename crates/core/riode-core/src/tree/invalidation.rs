// Single responsibility: Invalidation propagation algorithms accounting for Stretch dependencies.

use crate::tree::arena::TreeArena;
use crate::tree::flags::DirtyFlags;
use crate::tree::id::NodeId;

/// Marks a node dirty and propagates upward intrinsic measurements to containing layout boundaries.
pub fn mark_node_dirty(arena: &mut TreeArena, node_id: NodeId, flags: DirtyFlags) {
    if !arena.is_valid(node_id) {
        return;
    }
    arena
        .get_mut(node_id)
        .state
        .core
        .dirty
        .insert(flags | DirtyFlags::SUBTREE_DIRTY);
    // Every mark feeds the frame commit, not just subscriber-driven ones:
    // input and engine writes bypass the reactive drains, and without this
    // their nodes would never reach the damage plan. `commit_frame` dedups.
    arena.dirty_outbox.push((node_id, flags));

    let mut curr = node_id;
    while let Some(parent) = arena.parent(curr) {
        let p = arena.get_mut(parent);
        if p.state.core.dirty.contains(DirtyFlags::SUBTREE_DIRTY) {
            break;
        }
        p.state.core.dirty.insert(DirtyFlags::SUBTREE_DIRTY);
        curr = parent;
    }

    if flags.contains(DirtyFlags::MEASURE) {
        arena.get_mut(node_id).state.core.cache.clear();
        propagate_upward(arena, node_id);
    } else if flags.contains(DirtyFlags::LAYOUT) {
        arena.get_mut(node_id).state.core.cache.clear_layout();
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
