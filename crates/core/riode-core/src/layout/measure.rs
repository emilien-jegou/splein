// Single responsibility: Intrinsic sizing and content-leaf measurement.

use crate::foundation::{Constraints, IntrinsicSize, Size};
use crate::layout::group_measure::measure_group_intrinsic;
use crate::tree::kind::MeasureCtx;
use crate::tree::NodeId;
use crate::tree::TreeArena;

pub(crate) fn resolve_desired_dimension(size: Size, intrinsic: f32, parent_dim: Option<f32>) -> f32 {
    let safe_intrinsic = if intrinsic.is_finite() {
        intrinsic.max(0.0)
    } else {
        0.0
    };
    match size {
        Size::Fixed(px) => {
            if px.is_finite() {
                px.max(0.0)
            } else {
                0.0
            }
        }
        Size::Fit | Size::Fold | Size::Vw(_) | Size::Vh(_) | Size::Vmin(_) | Size::Vmax(_) => {
            safe_intrinsic
        }
        Size::Fill => parent_dim
            .filter(|p| p.is_finite() && *p >= 0.0)
            .unwrap_or(0.0),
        Size::Percent(pct) => parent_dim
            .filter(|p| p.is_finite() && *p >= 0.0)
            .map_or(0.0, |p| {
                let safe_pct = if pct.is_finite() { pct.max(0.0) } else { 0.0 };
                (p * safe_pct).max(0.0)
            }),
    }
}

pub(crate) fn compute_intrinsic(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    for_height: bool,
) -> IntrinsicSize {
    let style = arena.get(node_id).style.clone();
    if let (Size::Fixed(w), Size::Fixed(h)) = (style.width, style.height) {
        let safe = |value: f32| {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        };
        let pad = style.padding;
        let intrinsic = IntrinsicSize {
            width: safe(w) + pad.horizontal(),
            height: safe(h) + pad.vertical(),
        };
        arena
            .get_mut(node_id)
            .state
            .core
            .cache
            .store_intrinsic(constraints, for_height, intrinsic);
        return intrinsic;
    }

    if let Some(cached) = arena
        .get(node_id)
        .state
        .core
        .cache
        .get_intrinsic(&constraints, for_height)
    {
        return cached;
    }

    measure_intrinsic_uncached(arena, node_id, constraints, for_height)
}

pub(crate) fn compute_intrinsic_with_constraints(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    for_height: bool,
) -> IntrinsicSize {
    if let Some(cached) = arena
        .get(node_id)
        .state
        .core
        .cache
        .get_intrinsic(&constraints, for_height)
    {
        return cached;
    }
    measure_intrinsic_uncached(arena, node_id, constraints, for_height)
}

#[tracing::instrument(level = "trace", skip(arena), fields(node = node_id.index))]
fn measure_intrinsic_uncached(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    for_height: bool,
) -> IntrinsicSize {
    let _component_measure_span = crate::runtime::frame_profile::component_work_span(
        arena.get(node_id).component_owner.as_ref(),
        "intrinsic_measure",
    );
    if arena.get(node_id).kind.is_group() {
        let mut intrinsic = measure_group_intrinsic(arena, node_id, constraints, for_height);
        if let Some(h) = aspect_fit_height(&arena.get(node_id).style, constraints) {
            intrinsic.height = h.min(constraints.max_height);
        }
        arena
            .get_mut(node_id)
            .state
            .core
            .cache
            .store_intrinsic(constraints, for_height, intrinsic);
        return intrinsic;
    }

    let style = arena.get(node_id).style.clone();
    let resize_window = arena.resize_window_active();
    let node = arena.get_mut(node_id);
    let kind = &node.kind;
    let state = &mut node.state;
    let Some(primitive) = kind.primitive() else {
        return IntrinsicSize {
            width: 0.0,
            height: 0.0,
        };
    };
    let raw = primitive.measure(
        &style,
        state,
        &MeasureCtx {
            constraints,
            for_height,
            resize_window,
        },
    );

    let pad = style.padding;
    let mut intrinsic = IntrinsicSize {
        width: raw.width + pad.horizontal(),
        height: raw.height + pad.vertical(),
    };
    if let Some(height) = aspect_fit_height(&style, constraints) {
        intrinsic.height = height.min(constraints.max_height);
    }
    node.state
        .core
        .cache
        .store_intrinsic(constraints, for_height, intrinsic);
    intrinsic
}

pub(crate) fn aspect_fit_height(
    style: &crate::tree::NodeStyle,
    constraints: Constraints,
) -> Option<f32> {
    let ratio = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0)?;
    if !style.height.is_fit() {
        return None;
    }
    let w = match style.width {
        Size::Fixed(v) if v.is_finite() => Some(v.max(0.0)),
        Size::Percent(p) if constraints.max_width.is_finite() => {
            Some((constraints.max_width * p).max(0.0))
        }
        Size::Fill if constraints.max_width.is_finite() => Some(constraints.max_width.max(0.0)),
        _ => None,
    }?;
    Some(w / ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::NodeStyle;

    #[test]
    fn aspect_fit_height_derives_leaf_height_from_fixed_width() {
        let style = NodeStyle {
            width: Size::Fixed(320.0),
            height: Size::Fit,
            aspect_ratio: Some(2.0),
            ..NodeStyle::default()
        };

        assert_eq!(
            aspect_fit_height(&style, Constraints::UNCONSTRAINED),
            Some(160.0)
        );
    }
}
