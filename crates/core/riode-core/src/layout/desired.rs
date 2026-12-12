// Single responsibility: Desired dimension derivation and leaf refit — the per-child
// entry points the layout engine and wrap call.

use super::imports::*;
use super::measure::{compute_intrinsic, intrinsic_for, resolve_desired_dimension};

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

/// One axis' desired dimension, measured the way the size asks for.
///
/// The three intrinsic words are one measurement asked at three points, so the question lives here
/// once: `fit(min)` reads the floor's own number, `fit(max)` re-measures with the axis unbounded, and
/// everything else reads the measure the caller already holds.
fn axis_desire(
    arena: &mut TreeArena,
    child: NodeId,
    size: Size,
    axis: Direction,
    preferred: Px,
    parent: Option<f32>,
    probe: (Constraints, bool),
) -> Px {
    let (constraints, for_height) = probe;
    let measured = match size.intrinsic_kind() {
        Intrinsic::Preferred => preferred,
        kind => intrinsic_for(arena, child, axis, kind, constraints, for_height),
    };
    resolve_desired_dimension(size, measured, parent)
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
        return DesiredSize::default();
    }

    let node = arena.get(child_id);
    let (w_size, h_size) = (node.style.width, node.style.height);
    let flex = node.style.flex();

    let needs_intrinsic_w = w_size.measures_content();
    let needs_intrinsic_h = h_size.measures_content();

    let intrinsic = if needs_intrinsic_w || needs_intrinsic_h {
        compute_intrinsic(arena, child_id, constraints, for_height)
    } else {
        IntrinsicSize::default()
    };

    // The bounds clamp the *desire*, so the parent distributes against the size the box will
    // actually have, rather than splitting space for a box that then quietly resizes itself.
    let (width, height) = (
        axis_desire(
            arena,
            child_id,
            w_size,
            Direction::Horizontal,
            intrinsic.width,
            parent_width,
            (constraints, for_height),
        ),
        axis_desire(
            arena,
            child_id,
            h_size,
            Direction::Vertical,
            intrinsic.height,
            parent_height,
            (constraints, for_height),
        ),
    );
    DesiredSize::of(
        Px::from(flex.clamp_width(width.get())),
        Px::from(flex.clamp_height(height.get())),
    )
}
