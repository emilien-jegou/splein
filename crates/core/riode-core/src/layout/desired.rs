// Single responsibility: Desired dimension derivation and leaf refit — the per-child
// entry points the layout engine and wrap call.

use super::measure::{compute_intrinsic, resolve_desired_dimension};
use super::super::foundation::{Constraints, DesiredSize, IntrinsicSize, LayoutPresence};
use super::super::tree::{TreeArena, NodeId};

pub(crate) fn refit_leaf_to_width(arena: &mut TreeArena, id: NodeId, width: f32, resize_window: bool) {
    let style = arena.get(id).style.clone();
    if !arena.get(id).kind.is_leaf() {
        return;
    }
    let node = arena.get_mut(id);
    let kind = &node.kind;
    let state = &mut node.state;
    if let Some(primitive) = kind.primitive() {
        primitive.refit_to_width(&style, state, width, resize_window);
    }
}

pub(crate) fn compute_child_desired(
    arena: &mut TreeArena,
    child_id: NodeId,
    constraints: Constraints,
    parent_width: Option<f32>,
    parent_height: Option<f32>,
) -> DesiredSize {
    compute_child_desired_inner(
        arena,
        child_id,
        constraints,
        (parent_width, parent_height),
        false,
    )
}

pub(crate) fn compute_child_desired_for_height(
    arena: &mut TreeArena,
    child_id: NodeId,
    constraints: Constraints,
    parent_width: Option<f32>,
    parent_height: Option<f32>,
) -> DesiredSize {
    compute_child_desired_inner(
        arena,
        child_id,
        constraints,
        (parent_width, parent_height),
        true,
    )
}

fn compute_child_desired_inner(
    arena: &mut TreeArena,
    child_id: NodeId,
    constraints: Constraints,
    parent: (Option<f32>, Option<f32>),
    for_height: bool,
) -> DesiredSize {
    let (parent_width, parent_height) = parent;
    if arena.get(child_id).state.core.presence == LayoutPresence::Absent {
        return DesiredSize {
            width: 0.0,
            height: 0.0,
        };
    }

    let node = arena.get(child_id);
    let (w_size, h_size) = (node.style.width, node.style.height);
    let flex = node.style.flex();

    let needs_intrinsic_w = w_size.is_fit();
    let needs_intrinsic_h = h_size.is_fit();

    let intrinsic = if needs_intrinsic_w || needs_intrinsic_h {
        compute_intrinsic(arena, child_id, constraints, for_height)
    } else {
        IntrinsicSize {
            width: 0.0,
            height: 0.0,
        }
    };

    // The bounds clamp the *desire*, so the parent distributes against the size the box will
    // actually have, rather than splitting space for a box that then quietly resizes itself.
    DesiredSize {
        width: flex.clamp_width(resolve_desired_dimension(w_size, intrinsic.width, parent_width)),
        height: flex.clamp_height(resolve_desired_dimension(h_size, intrinsic.height, parent_height)),
    }
}
