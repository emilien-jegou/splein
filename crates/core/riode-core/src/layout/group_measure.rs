// Single responsibility: Bottom-up intrinsic size computation for flex Group containers.

use super::imports::*;
use super::baseline;
use super::desired::{compute_child_desired, compute_child_desired_for_height};
use super::buckets::plan_lines;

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
        let (main_d, cross_d) = match dir {
            Direction::Horizontal => (
                child_desired.width.get() + child_node.style.margin.horizontal(),
                child_desired.height.get() + child_node.style.margin.vertical(),
            ),
            Direction::Vertical => (
                child_desired.height.get() + child_node.style.margin.vertical(),
                child_desired.width.get() + child_node.style.margin.horizontal(),
            ),
        };
        mains.push(main_d);
        crosses.push(cross_d);
        main_total += main_d;
        cross_max = cross_max.max(cross_d);
    }
    (mains, crosses, main_total, cross_max)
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
    let children: Vec<NodeId> = arena
        .each_child(group_id)
        .filter(|id| {
            let style = &arena.get(*id).style;
            (style.reserve || !style.position.is_absolute())
                && arena.get(*id).state.core.presence.occupies_space()
        })
        .collect();

    let pad = arena.get(group_id).style.padding;
    let outer_max_width = constraints.max_width;
    let outer_max_height = constraints.max_height;
    let constraints = Constraints {
        min_width: (constraints.min_width - pad.horizontal()).max(0.0),
        max_width: (constraints.max_width - pad.horizontal()).max(0.0),
        min_height: (constraints.min_height - pad.vertical()).max(0.0),
        max_height: (constraints.max_height - pad.vertical()).max(0.0),
    };
    if children.is_empty() {
        return IntrinsicSize::of(Px::from(pad.horizontal()), Px::from(pad.vertical()));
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
            .map(|(child, cross)| cross - arena.get(*child).style.margin.vertical())
            .collect()
    } else {
        Vec::new()
    };
    if dir == Direction::Horizontal {
        cross_max = cross_max.max(baseline::room(arena, align, &children, &borders));
    }

    // Wrapped intrinsic: bucket mains into lines against the bounded axis.
    // Width is the widest line (capped by the offer); height stacks line
    // crosses with the cross gap. Child crosses are measured at the offered
    // width rather than the final line share — an approximation shared with
    // the single-line path, which likewise measures before allocation.
    // Unbounded wrapping degrades to the single-line sum below.
    let wrapping = wrap == Wrap::Auto;
    if wrapping {
        let bound = match dir {
            Direction::Horizontal => constraints.max_width,
            Direction::Vertical => constraints.max_height,
        };
        if bound.is_finite() {
            let lines = plan_lines(&mains, bound, gap_main);
            let mut wide = 0.0_f32;
            let mut tall = 0.0_f32;
            for (li, &(s, e)) in lines.iter().enumerate() {
                let line_w: f32 =
                    mains[s..e].iter().sum::<f32>() + (e.saturating_sub(s + 1)) as f32 * gap_main;
                wide = wide.max(line_w);
                let line_c: f32 = crosses[s..e].iter().cloned().fold(0.0, f32::max);
                // Each band is its own baseline group, exactly as it is at placement time.
                let baseline_c = if dir == Direction::Horizontal {
                    baseline::room(arena, align, &children[s..e], &borders[s..e])
                } else {
                    0.0
                };
                tall += line_c.max(baseline_c);
                if li + 1 < lines.len() {
                    tall += gap_cross;
                }
            }
            return match dir {
                Direction::Horizontal => IntrinsicSize::of(
                    Px::from(wide + pad.horizontal()).at_most(outer_max_width),
                    Px::from(tall + pad.vertical()),
                ),
                Direction::Vertical => IntrinsicSize::of(
                    Px::from(tall + pad.horizontal()),
                    Px::from(wide + pad.vertical()).at_most(outer_max_height),
                ),
            };
        }
    }

    main_total += (children.len().saturating_sub(1) as f32) * gap_main;

    match dir {
        Direction::Horizontal => IntrinsicSize::of(
            Px::from(main_total + pad.horizontal()),
            Px::from(cross_max + pad.vertical()),
        ),
        Direction::Vertical => IntrinsicSize::of(
            Px::from(cross_max + pad.horizontal()),
            Px::from(main_total + pad.vertical()),
        ),
    }
}
