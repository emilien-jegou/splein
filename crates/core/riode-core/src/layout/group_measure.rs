// Single responsibility: Bottom-up intrinsic size computation for flex Group containers.

use super::baseline;
use super::buckets::plan_lines;
use super::desired::{compute_child_desired, compute_child_desired_for_height};
use super::imports::*;

/// Computes intrinsic bounding size of a flex group from its children.
///
/// `for_height` propagates to children: height probes wrap nested paragraphs at the
/// offer, item probes keep max-content (the content leaf's wrap-width policy).
struct ChildIntrinsic<'a> {
    arena: &'a mut TreeArena,
    children: &'a [NodeId],
    constraints: Constraints,
    refs: (Option<f32>, Option<f32>),
    for_height: bool,
    dir: Direction,
}

fn measure_child_mains(input: ChildIntrinsic<'_>) -> (Vec<f32>, Vec<f32>, f32, f32) {
    let ChildIntrinsic {
        arena,
        children,
        constraints,
        refs,
        for_height,
        dir,
    } = input;
    let (ref_w, ref_h) = refs;
    let mut mains = Vec::with_capacity(children.len());
    let mut crosses = Vec::with_capacity(children.len());
    let mut main_total = 0.0f32;
    let mut cross_max = 0.0f32;
    for &child in children {
        let child_desired = if for_height {
            compute_child_desired_for_height(arena, child, constraints, ref_w, ref_h)
        } else {
            compute_child_desired(arena, child, constraints, ref_w, ref_h)
        };
        let child_node = arena.get(child);
        // A share in the child's margin is taken of the size the child was offered, which is the
        // containing block it was measured in.
        let margin = child_node
            .style
            .margin
            .resolved(Some(constraints.max_width));
        let (main_d, cross_d) = match dir {
            Direction::Horizontal => (
                child_desired.width.get() + margin.horizontal(None),
                child_desired.height.get() + margin.vertical(None),
            ),
            Direction::Vertical => (
                child_desired.height.get() + margin.vertical(None),
                child_desired.width.get() + margin.horizontal(None),
            ),
        };
        mains.push(main_d);
        crosses.push(cross_d);
        main_total += main_d;
        cross_max = cross_max.max(cross_d);
    }
    (mains, crosses, main_total, cross_max)
}

/// One wrapping group's inputs, gathered so the wrapped measurement reads as one call.
struct WrappedGroup<'a> {
    /// The tree, for the per-line baseline room.
    arena: &'a mut TreeArena,
    /// Which way the group flows.
    dir: Direction,
    /// Its cross alignment, which the baseline room reads.
    align: Alignment,
    /// Its flow children, in authored order.
    children: &'a [NodeId],
    /// Each child's cross extent.
    crosses: &'a [f32],
    /// Each child's cross extent less its vertical margins, which a baseline adds to.
    borders: &'a [f32],
    /// Each child's main extent.
    mains: &'a [f32],
    /// The main and cross gaps.
    gaps: (f32, f32),
    /// The bounded axis a line is planned against.
    bound: f32,
    /// The outer ceilings the answer is capped by.
    outer: (f32, f32),
    /// The group's padding.
    pad: Padding,
}

/// The intrinsic size of a wrapping group, or `None` when the axis it wraps against is unbounded —
/// in which case the caller's single-line sum is already the answer.
///
/// Each line is measured as its own band: the widest line is the width, and the height stacks the
/// lines' crosses with the cross gap. A horizontal line's baseline room is part of its band, exactly
/// as it is at placement time, because a 24 px run beside a 14 px one is taller than either.
fn wrapped_intrinsic(group: WrappedGroup<'_>) -> Option<IntrinsicSize> {
    let WrappedGroup {
        arena,
        dir,
        align,
        children,
        crosses,
        borders,
        mains,
        gaps: (gap_main, gap_cross),
        bound,
        outer: (outer_max_width, outer_max_height),
        pad,
    } = group;
    if !bound.is_finite() {
        return None;
    }
    let lines = plan_lines(mains, bound, gap_main);
    let mut wide = 0.0_f32;
    let mut tall = 0.0_f32;
    for (index, &(start, end)) in lines.iter().enumerate() {
        let line_w: f32 = mains[start..end].iter().sum::<f32>()
            + (end.saturating_sub(start + 1)) as f32 * gap_main;
        wide = wide.max(line_w);
        let line_c: f32 = crosses[start..end].iter().cloned().fold(0.0, f32::max);
        let baseline_c = if dir == Direction::Horizontal {
            baseline::room(
                arena,
                align,
                &children[start..end],
                &borders[start..end],
                // The container's own offer is the inline size its margins are shares of.
                Some(outer_max_width),
            )
        } else {
            0.0
        };
        tall += line_c.max(baseline_c);
        if index + 1 < lines.len() {
            tall += gap_cross;
        }
    }
    Some(match dir {
        Direction::Horizontal => IntrinsicSize::of(
            Px::from(wide + pad.horizontal(None)).at_most(outer_max_width),
            Px::from(tall + pad.vertical(None)),
        ),
        Direction::Vertical => IntrinsicSize::of(
            Px::from(tall + pad.horizontal(None)),
            Px::from(wide + pad.vertical(None)).at_most(outer_max_height),
        ),
    })
}

pub(crate) fn measure_group_intrinsic(
    arena: &mut TreeArena,
    group_id: NodeId,
    constraints: Constraints,
    for_height: bool,
) -> IntrinsicSize {
    let node = arena.get(group_id);
    let (dir, gap, wrap) = (
        node.style.layout.direction,
        node.style.layout.effective_gap(),
        node.style.layout.wrap,
    );
    let children = super::engine::classify_children(arena, group_id).normal;
    // An intrinsic pass has no containing block to name — the width a share is of is exactly what
    // this pass computes toward — so a percentage states nothing here (CSS's own rule). Placement,
    // which does know the block, resolves it for real.
    let pad = arena.get(group_id).style.padding;
    let outer_max_width = constraints.max_width;
    let outer_max_height = constraints.max_height;
    let constraints = constraints.inset_by(pad);
    if children.is_empty() {
        return IntrinsicSize::of(Px::from(pad.horizontal(None)), Px::from(pad.vertical(None)));
    }
    // An arrangement the app owns replaces the flow here for the same reason it replaces it in the
    // layout pass: `gap`, `wrap` and the tracks are not its vocabulary, so measuring this container as
    // if they were would size the box for a layout nobody is going to draw.
    if let Some(arranger) = arena.get(group_id).style.layout.arranger.clone() {
        return super::custom::measure(
            arena,
            super::custom::CustomMeasure {
                arranger: &arranger,
                children: &children,
                constraints,
                pad,
                outer: (outer_max_width, outer_max_height),
                probe: if for_height {
                    super::custom::Probe::Height
                } else {
                    super::custom::Probe::Width
                },
            },
        );
    }

    let ref_w = constraints
        .max_width
        .is_finite()
        .then_some(constraints.max_width);
    let ref_h = constraints
        .max_height
        .is_finite()
        .then_some(constraints.max_height);
    let (mains, crosses, mut main_total, mut cross_max) = measure_child_mains(ChildIntrinsic {
        arena,
        children: &children,
        constraints,
        refs: (ref_w, ref_h),
        for_height,
        dir,
    });

    let (gap_main, gap_cross) = gap.along(dir);
    // A baseline group can need more than its tallest box: a 24 px run beside a 14 px one keeps the
    // deeper descent, so the pair is taller than either. Only a horizontal flow has a baseline to
    // share, and `baseline::room` answers zero for a line that asked for nothing.
    let align = arena.get(group_id).style.layout.alignment;
    let borders: Vec<f32> = if dir == Direction::Horizontal {
        children
            .iter()
            .zip(&crosses)
            .map(|(child, cross)| {
                cross
                    - arena
                        .get(*child)
                        .style
                        .margin
                        .resolved(Some(constraints.max_width))
                        .vertical(None)
            })
            .collect()
    } else {
        Vec::new()
    };
    if dir == Direction::Horizontal {
        cross_max = cross_max.max(baseline::room(
            arena,
            align,
            &children,
            &borders,
            Some(constraints.max_width),
        ));
    }

    if wrap == Wrap::Auto {
        if let Some(intrinsic) = wrapped_intrinsic(WrappedGroup {
            arena,
            dir,
            align,
            children: &children,
            crosses: &crosses,
            borders: &borders,
            mains: &mains,
            gaps: (gap_main, gap_cross),
            bound: match dir {
                Direction::Horizontal => constraints.max_width,
                Direction::Vertical => constraints.max_height,
            },
            outer: (outer_max_width, outer_max_height),
            pad,
        }) {
            return intrinsic;
        }
    }

    main_total += (children.len().saturating_sub(1) as f32) * gap_main;
    single_line_intrinsic(dir, (main_total, cross_max), pad)
}

/// A group that fits on one line: the main extents plus their gaps, and the tallest cross.
///
/// The pair is the same pair however the group flows — only which of them becomes the width changes,
/// and that is the one thing `dir` decides here.
fn single_line_intrinsic(dir: Direction, (main, cross): (f32, f32), pad: Padding) -> IntrinsicSize {
    match dir {
        Direction::Horizontal => IntrinsicSize::of(
            Px::from(main + pad.horizontal(None)),
            Px::from(cross + pad.vertical(None)),
        ),
        Direction::Vertical => IntrinsicSize::of(
            Px::from(cross + pad.horizontal(None)),
            Px::from(main + pad.vertical(None)),
        ),
    }
}
