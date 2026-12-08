// Single responsibility: Coordination and execution of the layout pipeline passes.

use smallvec::SmallVec;

use super::imports::*;
use super::allocate_absolute::resolve_absolute_child;
use super::allocate_cross::{resolve_child_cross, CrossMargins};
use super::allocate_main::{allocate_main_axis, MainAllocPlan, MainAxisItems};
use super::desired::{compute_child_desired, refit_leaf_to_width};
use super::measure::{
    compute_intrinsic, compute_intrinsic_with_constraints,
};
use super::min_size::compute_min_size;
use super::report::LayoutResult;
use super::wrap::{layout_wrapped_horizontal, layout_wrapped_vertical, WrapLayout};

/// Assigns a child's slot rect, marking it for layout when the slot changed.
///
/// A repositioned child must re-resolve: its own descendants derive positions from
/// it, and the cached layout path returns without descending. Without the mark,
/// grandchildren keep stale rects after ancestor reallocations (ghost glyphs after
/// sibling churn, surviving even resizes). Unchanged slots keep the cache fast
/// path; the mark fires only on actual change, so layout still reaches fixpoint.
fn place_child(arena: &mut TreeArena, child: NodeId, rect: ResolvedRect) {
    // The bounds win over the split. The *desire* is clamped in the measure pass, so the parent
    // already distributed against a clamped size; this catches what allocation imposed afterwards —
    // a `fill` handed more than its `max_w`, a line band shorter than its `min_h`.
    let flex = arena.get(child).style.flex();
    let rect = ResolvedRect::new(
        rect.x,
        rect.y,
        flex.clamp_width(rect.width),
        flex.clamp_height(rect.height),
    );
    // A pure translation schedules nothing: children lay out against the
    // tight (w, h) below, which is unchanged, and the cached path still
    // refreshes absolute geometry (see below). Marking here used to dirty
    // every moved node, so shifting a spacer re-encoded all its siblings
    // instead of replaying them at the new origin. Size changes still mark:
    // a new box can reflow the interior.
    let prev = arena.get(child).resolved_rect;
    if prev.width != rect.width || prev.height != rect.height {
        arena.mark_dirty(child, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    }
    if prev != rect {
        // Any placement change (including pure translation, which schedules
        // nothing) invalidates cached absolute transforms: descendant chains
        // derive from this box. O(1) epoch bump, not a walk.
        arena.get_mut(child).resolved_rect = rect;
        arena.bump_tx_frame();
        // The move is only knowable here, before the old origin is gone: hand
        // it to the builtin FLIP, which seeds the offset the box is drawn at
        // while layout catches up (`roadmap/animation-triggers.md`).
        arena.seed_layout_offset(child, prev.x - rect.x, prev.y - rect.y);
    }
}

#[inline(always)]
pub(crate) fn layout_node_full(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    let _component_layout_span = component_work_span(
        arena.get(node_id).component_owner.as_ref(),
        "layout",
    );
    let dirty = arena.get(node_id).state.core.dirty;
    // A dirty descendant must still be visited: the cache only describes this node's own size,
    // and boundary resolution can land here even when this node was never marked dirty.
    let needs_full_pass = dirty.contains(DirtyFlags::LAYOUT)
        || dirty.contains(DirtyFlags::MEASURE)
        || dirty.contains(DirtyFlags::SUBTREE_DIRTY);
    tracing::debug!(
        "riode: layout visit {:?} dirty={:?} full_pass={}",
        node_id,
        dirty,
        needs_full_pass,
    );

    if !needs_full_pass {
        if let Some(cached) = arena.get(node_id).state.core.cache.get_layout(&constraints) {
            let prev = arena.get(node_id).resolved_rect;
            let final_rect = ResolvedRect::new(prev.x, prev.y, cached.width, cached.height);
            if final_rect != prev {
                arena.get_mut(node_id).resolved_rect = final_rect;
                arena.bump_tx_frame();
            }
            if arena.parent(node_id).is_some() {
                let abs_rect = ResolvedRect::new(
                    parent_abs.x + prev.x,
                    parent_abs.y + prev.y,
                    cached.width,
                    cached.height,
                );
                // Kept on the node as well as reported: a client reading its own geometry has no
                // other way to learn where it landed, and this is the frame's cached result.
                arena.get_mut(node_id).absolute_rect = abs_rect;
                result.record_cached(abs_rect);
            }
            return;
        }
    }

    perform_node_layout(arena, node_id, constraints, result, parent_abs);
}

// Uninstrumented hot inner function (runs 1000+ times per frame)
#[allow(clippy::needless_late_init)]
struct ChildBuckets {
    normal: SmallVec<[NodeId; 8]>,
    absolute: SmallVec<[NodeId; 2]>,
    collapsed: SmallVec<[NodeId; 2]>,
}

fn classify_children(arena: &TreeArena, node_id: NodeId) -> ChildBuckets {
    let mut buckets = ChildBuckets {
        normal: SmallVec::new(),
        absolute: SmallVec::new(),
        collapsed: SmallVec::new(),
    };
    for child in arena.each_child(node_id) {
        if arena.get(child).style.position.is_absolute() {
            buckets.absolute.push(child);
        } else if arena.get(child).state.core.presence.occupies_space() {
            buckets.normal.push(child);
        } else {
            buckets.collapsed.push(child);
        }
    }
    buckets
}

struct AxisInput<'a> {
    arena: &'a mut TreeArena,
    normal: &'a [NodeId],
    dir: Direction,
    content: (f32, f32),
    pad: Padding,
    align: Alignment,
}

struct AxisPrep {
    cross_content: SmallVec<[f32; 8]>,
    cross_offset: SmallVec<[f32; 8]>,
    desired_main: SmallVec<[f32; 8]>,
    is_fills: SmallVec<[bool; 8]>,
    grows: SmallVec<[f32; 8]>,
    shrinks: SmallVec<[f32; 8]>,
    margins: SmallVec<[f32; 8]>,
    min_mains: SmallVec<[f32; 8]>,
}

fn prepare_axis(input: AxisInput<'_>) -> AxisPrep {
    let AxisInput {
        arena,
        normal,
        dir,
        content: (content_w, content_h),
        pad,
        align,
    } = input;
    let mut prep = AxisPrep {
        cross_content: SmallVec::with_capacity(normal.len()),
        cross_offset: SmallVec::with_capacity(normal.len()),
        desired_main: SmallVec::with_capacity(normal.len()),
        is_fills: SmallVec::with_capacity(normal.len()),
        grows: SmallVec::with_capacity(normal.len()),
        shrinks: SmallVec::with_capacity(normal.len()),
        margins: SmallVec::with_capacity(normal.len()),
        min_mains: SmallVec::with_capacity(normal.len()),
    };
    match dir {
        Direction::Vertical => {
            for &child in normal {
                let (m, width_intent) = {
                    let n = arena.get(child);
                    (n.style.margin, n.style.width)
                };
                let intrinsic_cross = if width_intent.is_fit() || width_intent.is_fold() {
                    let probe = Constraints::loose(content_w, f32::INFINITY);
                    compute_intrinsic_with_constraints(arena, child, probe, false)
                        .width
                        .get()
                } else {
                    0.0
                };
                let (content, offset) = resolve_child_cross(
                    align,
                    content_w,
                    width_intent,
                    intrinsic_cross,
                    CrossMargins {
                        start: m.left.get(),
                        end: m.right.get(),
                    },
                );
                prep.cross_content.push(content);
                prep.cross_offset.push(pad.left.get() + offset);
                let d = compute_child_desired(
                    arena,
                    child,
                    Constraints::tight_width(content),
                    Some(content_w),
                    Some(content_h),
                );
                let block_floor = compute_min_size(arena, child, Direction::Vertical)
                    + arena.get(child).style.margin.vertical();
                let n = arena.get(child);
                prep.desired_main.push(d.height.get() + n.style.margin.vertical());
                prep.is_fills
                    .push(n.style.height.is_fill() || n.style.height.is_fold());
                prep.grows.push(n.style.grow);
                prep.shrinks.push(n.style.shrink);
                prep.margins.push(n.style.margin.vertical());
                prep.min_mains.push(block_floor);
            }
        }
        Direction::Horizontal => {
            for &child in normal {
                let d = compute_child_desired(
                    arena,
                    child,
                    Constraints::loose(content_w, content_h),
                    Some(content_w),
                    Some(content_h),
                );
                let margin_h = arena.get(child).style.margin.horizontal();
                let inline_floor =
                    compute_min_size(arena, child, Direction::Horizontal) + margin_h;
                let n = arena.get(child);
                prep.desired_main
                    .push(d.width.get() + n.style.margin.horizontal());
                prep.is_fills
                    .push(n.style.width.is_fill() || n.style.width.is_fold());
                prep.grows.push(n.style.grow);
                prep.shrinks.push(n.style.shrink);
                prep.margins.push(n.style.margin.horizontal());
                prep.min_mains.push(inline_floor);
                prep.cross_content.push(0.0);
                prep.cross_offset.push(0.0);
            }
        }
    }
    prep
}

struct SingleLine<'a> {
    normal: &'a [NodeId],
    dir: Direction,
    align: Alignment,
    pad: Padding,
    content: (f32, f32),
    avail_main: f32,
    dist: Distribution,
    gap_main: f32,
    prep: &'a AxisPrep,
}

fn place_single_line(
    arena: &mut TreeArena,
    line: SingleLine<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let SingleLine {
        normal,
        dir,
        align,
        pad,
        content: (_content_w, content_h),
        avail_main,
        dist,
        gap_main,
        prep,
    } = line;
    let plan = allocate_main_axis(
        avail_main,
        gap_main,
        dist,
        &MainAxisItems {
            desired: &prep.desired_main,
            is_fill: &prep.is_fills,
            grow: &prep.grows,
            shrink: &prep.shrinks,
            margins: &prep.margins,
            min_sizes: &prep.min_mains,
        },
    );
    let mut cross_content = prep.cross_content.clone();
    let mut cross_offset = prep.cross_offset.clone();
    if dir == Direction::Horizontal {
        for (i, &child) in normal.iter().enumerate() {
            let assigned_w = (plan.sizes[i] - prep.margins[i]).max(0.0);
            let (m, height_intent) = {
                let n = arena.get(child);
                (n.style.margin, n.style.height)
            };
            let intrinsic_cross = if height_intent.is_fit() {
                compute_child_desired(
                    arena,
                    child,
                    Constraints::tight_width(assigned_w),
                    None,
                    None,
                )
                .height
                .get()
            } else {
                0.0
            };
            let (content, offset) = resolve_child_cross(
                align,
                content_h,
                height_intent,
                intrinsic_cross,
                CrossMargins {
                    start: m.top.get(),
                    end: m.bottom.get(),
                },
            );
            cross_content[i] = content;
            cross_offset[i] = pad.top.get() + offset;
        }
    }
    let total_used = if !plan.sizes.is_empty() {
        plan.sizes.iter().sum::<f32>() + (plan.sizes.len() - 1) as f32 * plan.gap_px
    } else {
        0.0
    };
    let cursor = match dist {
        // `Around` bakes whole gaps between items, so the leftover is one
        // gap: half of it leads (the other half trails the last item).
        Distribution::Center | Distribution::Around if avail_main.is_finite() => {
            ((avail_main - total_used) * 0.5).max(0.0)
        }
        // `Evenly` bakes `count - 1` of its `count + 1` gaps between items,
        // so the leftover is exactly the leading gap.
        Distribution::End | Distribution::Evenly if avail_main.is_finite() => {
            (avail_main - total_used).max(0.0)
        }
        _ => 0.0,
    };
    place_main_children(
        arena,
        MainPlacement {
            normal,
            dir,
            pad,
            plan: &plan,
            prep,
            cross_content: &cross_content,
            cross_offset: &cross_offset,
            cursor,
        },
        result,
        node_abs,
    )
}

struct MainPlacement<'a> {
    normal: &'a [NodeId],
    dir: Direction,
    pad: Padding,
    plan: &'a MainAllocPlan,
    prep: &'a AxisPrep,
    cross_content: &'a [f32],
    cross_offset: &'a [f32],
    cursor: f32,
}

fn place_main_children(
    arena: &mut TreeArena,
    place: MainPlacement<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let MainPlacement {
        normal,
        dir,
        pad,
        plan,
        prep,
        cross_content,
        cross_offset,
        mut cursor,
    } = place;
    for (i, &child) in normal.iter().enumerate() {
        let main_alloc = plan.sizes[i];
        let main_m_start = {
            let n = arena.get(child);
            match dir {
                Direction::Horizontal => n.style.margin.left.get(),
                Direction::Vertical => n.style.margin.top.get(),
            }
        };
        let content_cross = cross_content[i].max(0.0);
        let offset_cross = cross_offset[i];
        let main_len = (main_alloc - prep.margins[i]).max(0.0);
        let rect = match dir {
            Direction::Horizontal => ResolvedRect::new(
                pad.left.get() + cursor + main_m_start,
                offset_cross,
                main_len,
                content_cross,
            ),
            Direction::Vertical => ResolvedRect::new(
                offset_cross,
                pad.top.get() + cursor + main_m_start,
                content_cross,
                main_len,
            ),
        };
        cursor += main_alloc;
        if i + 1 < normal.len() {
            cursor += plan.gap_px;
        }
        place_child(arena, child, rect);
        layout_node_full(
            arena,
            child,
            Constraints::tight(rect.width, rect.height),
            result,
            node_abs,
        );
    }
    cursor
}

struct CollapsedFlow {
    dir: Direction,
    pad: Padding,
    flow_end: f32,
}

fn place_collapsed(
    arena: &mut TreeArena,
    collapsed: &[NodeId],
    flow: CollapsedFlow,
    result: &mut LayoutResult,
    node_abs: Point,
) {
    let CollapsedFlow { dir, pad, flow_end } = flow;
    for &child in collapsed {
        let rect = match dir {
            Direction::Vertical => ResolvedRect::new(pad.left.get(), pad.top.get() + flow_end, 0.0, 0.0),
            Direction::Horizontal => ResolvedRect::new(pad.left.get() + flow_end, pad.top.get(), 0.0, 0.0),
        };
        place_child(arena, child, rect);
        layout_node_full(arena, child, Constraints::tight(0.0, 0.0), result, node_abs);
    }
}

struct AbsoluteBox {
    content: (f32, f32),
    pad: Padding,
}

fn place_absolute(
    arena: &mut TreeArena,
    absolute: &[NodeId],
    bx: AbsoluteBox,
    result: &mut LayoutResult,
    node_abs: Point,
) {
    let (content_w, content_h) = bx.content;
    let pad = bx.pad;
    for &child in absolute {
        let fixed = arena.get(child).style.position == Position::Fixed;
        // A fixed box measures and anchors against the WINDOW surface, not the
        // parent's content box — so both the desired size and the anchor
        // resolution use the window dims (T3.2).
        let (bw, bh) = if fixed { arena.window_size() } else { (content_w, content_h) };
        let d = compute_child_desired(
            arena,
            child,
            Constraints::loose(bw, bh),
            Some(bw),
            Some(bh),
        );
        let slot = resolve_absolute_child(arena.get(child), bw, bh, d.width.get(), d.height.get());
        // `resolved_rect` is parent-local: a fixed slot lives in window coords,
        // so store `slot - parent_abs` and descend with the window-anchored
        // origin as the subtree's parent_abs — the child's absolute_rect then
        // lands on the window surface.
        let (rect, child_abs) = if fixed {
            (
                ResolvedRect::new(
                    slot.x - node_abs.x,
                    slot.y - node_abs.y,
                    slot.width,
                    slot.height,
                ),
                Point::new(slot.x, slot.y),
            )
        } else {
            (
                ResolvedRect::new(pad.left.get() + slot.x, pad.top.get() + slot.y, slot.width, slot.height),
                node_abs,
            )
        };
        place_child(arena, child, rect);
        layout_node_full(
            arena,
            child,
            Constraints::tight(rect.width, rect.height),
            result,
            child_abs,
        );
    }
}

struct FinalizeInput<'a> {
    arena: &'a mut TreeArena,
    node_id: NodeId,
    w: f32,
    h: f32,
    node_abs: Point,
    constraints: Constraints,
    result: &'a mut LayoutResult,
}

fn finalize_layout(input: FinalizeInput<'_>) {
    let FinalizeInput {
        arena,
        node_id,
        w,
        h,
        node_abs,
        constraints,
        result,
    } = input;
    let prev = arena.get(node_id).resolved_rect;
    let final_rect = ResolvedRect::new(prev.x, prev.y, w, h);
    let is_boundary = arena.get(node_id).is_layout_boundary();
    let is_root = arena.parent(node_id).is_none();
    let abs_rect = ResolvedRect::new(node_abs.x, node_abs.y, w, h);
    if arena.get(node_id).resolved_rect != final_rect {
        arena.get_mut(node_id).resolved_rect = final_rect;
        arena.bump_tx_frame();
    }
    let root = arena.get_mut(node_id);
    root.absolute_rect = abs_rect;
    tracing::debug!("riode: layout computed {:?} rect={:?}", node_id, final_rect,);
    root.state.core.cache.store_layout(constraints, final_rect);
    root.state.core.dirty.remove(DirtyFlags::LAYOUT);
    root.state.core.dirty.remove(DirtyFlags::MEASURE);
    if is_root {
        result.mark_laid_out();
    } else {
        result.record_recomputed(abs_rect);
    }
    if is_boundary && !is_root {
        result.record_boundary(abs_rect);
    }
}

struct WrappedFlow<'a> {
    normal: &'a [NodeId],
    prep: &'a AxisPrep,
    content: (f32, f32),
    pad: Padding,
    align: Alignment,
    dist: Distribution,
    gap_main: f32,
    gap_cross: f32,
    horizontal: bool,
    force_cols: Option<usize>,
    content_dist: Option<Distribution>,
}

fn place_wrapped(
    arena: &mut TreeArena,
    flow: WrappedFlow<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let WrappedFlow {
        normal,
        prep,
        content: (content_w, content_h),
        pad,
        align,
        dist,
        gap_main,
        gap_cross,
        horizontal,
        force_cols,
        content_dist,
    } = flow;
    let layout = WrapLayout {
        normal,
        desired: &prep.desired_main,
        is_fill: &prep.is_fills,
        grow: &prep.grows,
        shrink: &prep.shrinks,
        margins: &prep.margins,
        min_sizes: &prep.min_mains,
        content_w,
        content_h,
        pad,
        align,
        dist,
        gap_main,
        gap_cross,
        force_cols,
        content: content_dist,
    };
    if horizontal {
        layout_wrapped_horizontal(arena, layout, result, node_abs)
    } else {
        layout_wrapped_vertical(arena, layout, result, node_abs)
    }
}

/// The band-path column count for this pass: `cols=` forces the band path on
/// a horizontal flow even with wrap off — a column count IS a wrapping
/// statement (T4.3). The count recomputes from the content width every pass.
fn grid_col_count(
    dir: Direction,
    cols: Option<GridCols>,
    content_w: f32,
    gap_main: f32,
) -> Option<usize> {
    if dir != Direction::Horizontal {
        return None;
    }
    cols.map(|c| c.column_count(Px::from(content_w), gap_main))
}

/// Times a boundary's whole subtree, then hands the work to the dispatcher.
///
/// The unit is the boundary, because it is the only box the engine can skip, cache or replay —
/// a node's own recompute is not a cost anyone can act on, and the frame's layout total says
/// nothing about which subtree spent it. Nested boundaries nest: each call times its own subtree,
/// the parent's clock already running.
///
/// A node that is not a boundary pays one dirty-flag read and takes no clock. The record is taken
/// after the dispatcher returns rather than in `finalize_layout`, so every early return inside the
/// placement code is covered by construction.
fn perform_node_layout(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    if !arena.get(node_id).is_layout_boundary() {
        return perform_node_layout_inner(arena, node_id, constraints, result, parent_abs);
    }
    let started = Instant::now();
    perform_node_layout_inner(arena, node_id, constraints, result, parent_abs);
    let elapsed = started.elapsed();
    result.record_subtree(arena.get(node_id).absolute_rect, elapsed);
}

// The hot inner dispatcher; most of its lines are the three placement
// calls' plumbing, not logic.
#[allow(clippy::too_many_lines)]
fn perform_node_layout_inner(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    let (w, h) = resolve_node_bounds(arena, node_id, constraints);
    let resize_window = arena.resize_window_active();
    refit_leaf_to_width(arena, node_id, w, resize_window);
    let pad = arena.get(node_id).style.padding;
    let (content_w, content_h) = (
        (w - pad.horizontal()).max(0.0),
        (h - pad.vertical()).max(0.0),
    );
    let ChildBuckets {
        normal,
        absolute,
        collapsed,
    } = classify_children(arena, node_id);
    let (dir, gap, align, dist, flow_wrap, cols, content) = {
        let l = arena.get(node_id).style.layout;
        (
            l.direction,
            l.effective_gap(),
            l.alignment,
            l.distribution,
            l.flow_wrap,
            l.cols,
            l.content,
        )
    };
    let (gap_main, gap_cross) = gap.along(dir);
    let wrapping = flow_wrap == FlowWrap::Wrap;
    let cols_mode = grid_col_count(dir, cols, content_w, gap_main);
    let avail_main = match dir {
        Direction::Horizontal => content_w,
        Direction::Vertical => content_h,
    };
    let node_abs = Point::new(
        parent_abs.x + arena.get(node_id).resolved_rect.x,
        parent_abs.y + arena.get(node_id).resolved_rect.y,
    );
    let prep = prepare_axis(AxisInput {
        arena,
        normal: &normal,
        dir,
        content: (content_w, content_h),
        pad,
        align,
    });
    let wrapped_h = (dir == Direction::Horizontal && wrapping) || cols_mode.is_some();
    let wrapped_v = dir == Direction::Vertical && wrapping && content_h.is_finite();
    let flow_end = if wrapped_h || wrapped_v {
        place_wrapped(
            arena,
            WrappedFlow {
                normal: &normal,
                prep: &prep,
                content: (content_w, content_h),
                pad,
                align,
                dist,
                gap_main,
                gap_cross,
                horizontal: wrapped_h,
                force_cols: cols_mode,
                content_dist: content,
            },
            result,
            node_abs,
        )
    } else {
        place_single_line(
            arena,
            SingleLine {
                normal: &normal,
                dir,
                align,
                pad,
                content: (content_w, content_h),
                avail_main,
                dist,
                gap_main,
                prep: &prep,
            },
            result,
            node_abs,
        )
    };
    place_collapsed(
        arena,
        &collapsed,
        CollapsedFlow { dir, pad, flow_end },
        result,
        node_abs,
    );
    place_absolute(
        arena,
        &absolute,
        AbsoluteBox {
            content: (content_w, content_h),
            pad,
        },
        result,
        node_abs,
    );

    finalize_layout(FinalizeInput {
        arena,
        node_id,
        w,
        h,
        node_abs,
        constraints,
        result,
    });
}

fn promote_flex_fit(size: Size, flex: Flex) -> Size {
    if size.is_fit() && flex.takes_free_space(false) {
        Size::Fill
    } else {
        size
    }
}

fn resolve_node_bounds(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
) -> (f32, f32) {
    let node = arena.get(node_id);
    let flex = node.style.flex();
    // A box that asked for a share of the free space has no desire of its own on that axis, so a
    // `Fit` axis behaves as `Fill` would: it takes the bound the parent gave it. Without this the
    // intrinsic pass below overwrote the share with the content width (zero, for an empty box).
    // Viewport units resolve HERE, not at the style: the window is fresh every pass, so a
    // resize re-resolves a `vw`/`vh` box without a reconcile (T3.3).
    let (w_size, h_size) = (
        promote_flex_fit(node.style.width.resolve_viewport(arena.window_size()), flex),
        promote_flex_fit(node.style.height.resolve_viewport(arena.window_size()), flex),
    );

    let (mut w, mut h) = (
        resolve_axis(w_size, constraints.max_width, constraints.is_tight_width()),
        resolve_axis(
            h_size,
            constraints.max_height,
            constraints.is_tight_height(),
        ),
    );

    if w_size.is_fit() || h_size.is_fit() {
        // Width sizes the item (max-content role, then capped): a `Fit` leaf in
        // a row keeps max-content so rows shrink-to-floor or overflow exactly
        // as before — narrowing re-wraps through the tight follow-up pass.
        // Retained for the height fast path below.
        let mut width_intrinsic: Option<IntrinsicSize> = None;
        if w_size.is_fit() && !constraints.is_tight_width() {
            let intrinsic = compute_intrinsic(arena, node_id, constraints, false);
            w = intrinsic.width.at_most(constraints.max_width).get();
            width_intrinsic = Some(intrinsic);
        }
        // Height sizes the box (wrapped role): re-measure at the resolved width
        // so a capped fit container reports wrapped height, not single-line
        // height. Fast path: when the unwrapped width already fits, no wrap
        // occurred and the item probe's height is final — this keeps
        // non-wrapping layouts at exactly one shaping pass, as before.
        if h_size.is_fit() && !constraints.is_tight_height() {
            let reused = width_intrinsic
                .filter(|i| i.width.get() <= w + 0.01)
                .map(|i| i.height);
            match reused {
                Some(h_full) => {
                    h = h_full.at_most(constraints.max_height).get();
                }
                None => {
                    let height_constraints = Constraints::loose(w, constraints.max_height);
                    let wrapped = compute_intrinsic(arena, node_id, height_constraints, true);
                    h = wrapped.height.at_most(constraints.max_height).get();
                }
            }
        }
    }

    // Aspect ratio derives the `Fit` axis from the determined one: a `320×Fit`
    // card at 16/9 resolves height as `w / r` before layout finalizes, so line
    // heights and paint see the final box. Needs one finite determined axis;
    // `Fit×Fit` stays content-sized and unbounded `Fill` stays unbounded.
    if let Some(ratio) = arena.get(node_id).style.aspect_ratio {
        if ratio.is_finite() && ratio > 0.0 {
            if !w_size.is_fit() && h_size.is_fit() && w.is_finite() {
                h = (w / ratio).min(constraints.max_height).max(0.0);
            } else if !h_size.is_fit() && w_size.is_fit() && h.is_finite() {
                w = (h * ratio).min(constraints.max_width).max(0.0);
            }
        }
    }

    // The bounds are the last word on this box's own size: they hold whatever intent, tight bound
    // or aspect ratio produced it, so a `max_w` is never merely advisory.
    (
        flex.clamp_width(w.max(0.0)),
        flex.clamp_height(h.max(0.0)),
    )
}

/// Resolves one axis: a tight bound is already final, so intent must not be re-applied.
///
/// NOTE: this makes fixed-size nodes track tight bounds (a fixed root stretches with
/// the window; stage2 2.2 depends on it). A fixed root that outgrows nothing must not
/// repaint preserved pixels — that is the damage pass's job (growth emits exposed
/// bands, not the union), not layout's.
fn resolve_axis(size: Size, bound: f32, is_tight: bool) -> f32 {
    if is_tight {
        return if bound.is_finite() {
            bound.max(0.0)
        } else {
            0.0
        };
    }
    match size {
        Size::Fixed(value) => {
            if value.is_finite() {
                value.max(0.0).min(bound.max(0.0))
            } else {
                bound
            }
        }
        // Viewport units never meet this match: `resolve_node_bounds` folds
        // them to fixed px against the window before sizing begins.
        Size::Vw(_) | Size::Vh(_) | Size::Vmin(_) | Size::Vmax(_) => bound,
        Size::Percent(ratio) => {
            if bound.is_finite() {
                (bound * ratio).max(0.0)
            } else {
                bound
            }
        }
        Size::Fill | Size::Fit | Size::Fold => bound,
    }
}

#[cfg(test)]
mod tests {
    use super::promote_flex_fit;
    use super::super::imports::*;

    #[test]
    fn flex_grow_promotes_fit_independently_of_axis() {
        let growing = Flex {
            grow: 1.0,
            ..Flex::DEFAULT
        };
        assert_eq!(promote_flex_fit(Size::Fit, growing), Size::Fill);
        assert_eq!(promote_flex_fit(Size::Fill, growing), Size::Fill);
        assert_eq!(promote_flex_fit(Size::Fit, Flex::DEFAULT), Size::Fit);
    }
}
