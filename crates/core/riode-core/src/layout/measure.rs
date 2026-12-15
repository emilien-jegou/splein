// Single responsibility: Intrinsic sizing and content-leaf measurement.

use super::group_measure::measure_group_intrinsic;
use super::imports::*;

pub(crate) fn resolve_desired_dimension(size: Size, intrinsic: Px, parent_dim: Option<f32>) -> Px {
    match size {
        Size::Fixed(px) => Px::from(px),
        Size::Auto
        | Size::Fit
        | Size::FitMin
        | Size::FitMax
        | Size::Fold
        | Size::Vw(_)
        | Size::Vh(_)
        | Size::Vmin(_)
        | Size::Vmax(_) => intrinsic,
        Size::Fill { .. } => Px::from(parent_dim.unwrap_or(0.0)),
        Size::Percent(pct) => Px::from(parent_dim.unwrap_or(0.0) * ratio_or_zero(pct)),
    }
}

/// The width an aspect fit may reason from, if the constraints give one: an unbounded axis has no
/// width to derive a height from, which is `None` rather than a zero-height box.
fn ceiling(width: f32) -> Option<Px> {
    match Bound::at(width) {
        Bound::At(px) => Some(px),
        Bound::Unbounded => None,
    }
}

/// A ratio's own sanity: a percentage outside `[0, 1]`-ish is still a percentage, but a `NaN` one
/// is no percentage at all, so it contributes nothing instead of poisoning the product.
fn ratio_or_zero(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.max(0.0)
    } else {
        0.0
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
        // An intrinsic pass has no containing block to name (see `group_measure`): a share in the
        // padding states nothing toward the size it would be measured against.
        let pad = style.padding;
        let intrinsic = IntrinsicSize::of(
            Px::from(w + pad.horizontal(None)),
            Px::from(h + pad.vertical(None)),
        );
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
    let _component_measure_span = component_work_span(
        arena.get(node_id).component_owner.as_ref(),
        "intrinsic_measure",
    );
    if arena.get(node_id).kind.is_group() {
        let mut intrinsic = measure_group_intrinsic(arena, node_id, constraints, for_height);
        if let Some(h) = aspect_fit_height(&arena.get(node_id).style, constraints) {
            intrinsic.height = h.at_most(constraints.max_height);
        }
        arena
            .get_mut(node_id)
            .state
            .core
            .cache
            .store_intrinsic(constraints, for_height, intrinsic);
        return intrinsic;
    }

    // The window flag is read before the node is borrowed mutably, then the node is split into
    // disjoint field borrows: the `style.clone()` this replaces copied a whole `NodeStyle` — its
    // paint layers and sharing groups — for every intrinsic measurement of every leaf.
    let resize_window = arena.resize_window_active();
    let node = arena.get_mut(node_id);
    let kind = &node.kind;
    let style = &node.style;
    let state = &mut node.state;
    let Some(primitive) = kind.primitive() else {
        return IntrinsicSize::default();
    };
    let raw = primitive.measure(
        style,
        state,
        &MeasureCtx {
            constraints,
            for_height,
            resize_window,
        },
    );

    let pad = style.padding;
    let mut intrinsic = IntrinsicSize::of(
        Px::from(raw.width.get() + pad.horizontal(None)),
        Px::from(raw.height.get() + pad.vertical(None)),
    );
    if let Some(height) = aspect_fit_height(&style, constraints) {
        intrinsic.height = height.at_most(constraints.max_height);
    }
    node.state
        .core
        .cache
        .store_intrinsic(constraints, for_height, intrinsic);
    intrinsic
}

/// The intrinsic `size` asks for, on one axis — the three measurements content has.
///
/// `Preferred` is the measure the caller already holds (so this never re-measures the common case);
/// `Min` is the shrink floor's own number, which is the narrowest a run can be without breaking a
/// word; `Max` is the same content measured with the axis unbounded, which is the size it would take
/// if nothing wrapped it. Asking the *size* rather than matching `Fit` at each call site is what
/// keeps a `fit(min)` box and a `fit(min)` track reading the same measurement.
pub(crate) fn intrinsic_for(
    arena: &mut TreeArena,
    node: NodeId,
    axis: Direction,
    kind: Intrinsic,
    probe: (Constraints, bool),
) -> Px {
    let (constraints, for_height) = probe;
    match kind {
        Intrinsic::Min => Px::from(super::min_size::compute_min_size(arena, node, axis)),
        Intrinsic::Max => {
            let unbounded = match axis {
                Direction::Horizontal => Constraints {
                    max_width: f32::INFINITY,
                    ..constraints
                },
                Direction::Vertical => Constraints {
                    max_height: f32::INFINITY,
                    ..constraints
                },
            };
            let measured = compute_intrinsic(arena, node, unbounded, for_height);
            match axis {
                Direction::Horizontal => measured.width,
                Direction::Vertical => measured.height,
            }
        }
        Intrinsic::Preferred => Px::ZERO,
    }
}

pub(crate) fn aspect_fit_height(style: &NodeStyle, constraints: Constraints) -> Option<Px> {
    let ratio = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0)?;
    if !style.height.measures_content() {
        return None;
    }
    let w = match style.width {
        Size::Fixed(v) => Px::new(v)?,
        Size::Percent(p) => ceiling(constraints.max_width)? * ratio_or_zero(p),
        Size::Fill { .. } => ceiling(constraints.max_width)?,
        // A `fit` width is the content's own, so the ratio usually has nothing to divide — except
        // when the caller states an *exact* width, which is what a track cell does: the cell hands
        // the child a tight box, and inside one "as wide as the content" and "as wide as the cell"
        // are the same width. Without this a `<Image w="fit" ratio="16:9">` in a column would state
        // the ratio and paint nothing, which is the case the prop exists for.
        Size::Auto | Size::Fit | Size::Fold if constraints.min_width == constraints.max_width => {
            ceiling(constraints.max_width)?
        }
        _ => return None,
    };
    Some(w / ratio)
}

#[cfg(test)]
mod tests {
    use super::super::imports::*;
    use super::*;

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
            Some(Px::from(160.0))
        );
    }

    /// A track cell hands the child a *tight* box, and inside one a `fit` width is the cell's: the
    /// ratio has a width to divide even though the author never stated one.
    #[test]
    fn a_tight_cell_gives_a_fit_width_its_ratio() {
        let style = NodeStyle {
            width: Size::Fit,
            height: Size::Fit,
            aspect_ratio: Some(2.0),
            ..NodeStyle::default()
        };

        assert_eq!(
            aspect_fit_height(&style, Constraints::tight_width(320.0)),
            Some(Px::from(160.0)),
            "the cell's width is the content width, so 320 / 2 is the height"
        );
        assert_eq!(
            aspect_fit_height(&style, Constraints::loose(320.0, f32::INFINITY)),
            None,
            "a loose box states a ceiling, not a width: the content decides, and the ratio waits"
        );
    }
}
