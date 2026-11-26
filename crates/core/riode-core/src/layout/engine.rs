// Single responsibility: Coordination and execution of the layout pipeline passes.

use smallvec::SmallVec;

use crate::foundation::{
    Constraints, Direction, Distribution, FlowWrap, Point, ResolvedRect, Size,
};
use crate::layout::allocate_absolute::resolve_absolute_child;
use crate::layout::allocate_cross::{resolve_child_cross, CrossMargins};
use crate::layout::allocate_main::{allocate_main_axis, MainAxisItems};
use crate::layout::measure::{
    compute_child_desired, compute_intrinsic, compute_intrinsic_with_constraints,
    refit_leaf_to_width,
};
use crate::layout::min_size::compute_min_size;
use crate::layout::report::LayoutResult;
use crate::layout::wrap::{layout_wrapped_horizontal, layout_wrapped_vertical, WrapLayout};
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, NodeId};

pub fn layout_node(arena: &mut TreeArena, node_id: NodeId, constraints: Constraints) {
    let mut result = LayoutResult::default();
    layout_node_full(arena, node_id, constraints, &mut result, Point::ZERO);
}

/// Assigns a child's slot rect, marking it for layout when the slot changed.
///
/// A repositioned child must re-resolve: its own descendants derive positions from
/// it, and the cached layout path returns without descending. Without the mark,
/// grandchildren keep stale rects after ancestor reallocations (ghost glyphs after
/// sibling churn, surviving even resizes). Unchanged slots keep the cache fast
/// path; the mark fires only on actual change, so layout still reaches fixpoint.
fn place_child(arena: &mut TreeArena, child: NodeId, rect: ResolvedRect) {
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
    }
}

#[inline(always)]
pub fn layout_node_full(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    let _component_layout_span = crate::runtime::frame_profile::component_work_span(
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
fn perform_node_layout(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    let (w, h) = resolve_node_bounds(arena, node_id, constraints);
    // A run must not paint wider than the inline size its parent actually assigned to it.
    let resize_window = arena.resize_window_active();
    refit_leaf_to_width(arena, node_id, w, resize_window);

    // Padding insets the content box children lay out in; the node's own box
    // keeps the full size (paint covers it all).
    let pad = arena.get(node_id).style.padding;
    let content_w = (w - pad.horizontal()).max(0.0);
    let content_h = (h - pad.vertical()).max(0.0);

    let mut normal: SmallVec<[NodeId; 8]> = SmallVec::new();
    let mut absolute: SmallVec<[NodeId; 2]> = SmallVec::new();
    let mut collapsed: SmallVec<[NodeId; 2]> = SmallVec::new();

    // Borrowed iteration: `children()` would copy the whole child list
    // first (heap past 8 children) for what is a pure classification scan.
    for child in arena.each_child(node_id) {
        if arena.get(child).style.is_absolute {
            absolute.push(child);
        } else if arena.get(child).state.core.presence.occupies_space() {
            normal.push(child);
        } else {
            collapsed.push(child);
        }
    }

    let (dir, gap, align, dist, flow_wrap) = {
        let l = arena.get(node_id).style.layout;
        (l.direction, l.gap, l.alignment, l.distribution, l.flow_wrap)
    };
    let gap_main = gap.main_px();
    let gap_cross = gap.cross_px();
    let wrapping = flow_wrap == FlowWrap::Wrap;

    let avail_main = match dir {
        Direction::Horizontal => content_w,
        Direction::Vertical => content_h,
    };

    let node_abs = Point::new(
        parent_abs.x + arena.get(node_id).resolved_rect.x,
        parent_abs.y + arena.get(node_id).resolved_rect.y,
    );

    // Per-child resolved cross content box, index-aligned with `normal`. Both axes are
    // resolved before main allocation so wrapping width is final when content is measured.
    let mut cross_content: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());
    let mut cross_offset: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());
    let mut desired_main: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());
    let mut is_fills: SmallVec<[bool; 8]> = SmallVec::with_capacity(normal.len());
    let mut shrinks: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());
    let mut margins: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());
    let mut min_mains: SmallVec<[f32; 8]> = SmallVec::with_capacity(normal.len());

    match dir {
        // Width (cross) is resolved first: it governs content wrapping and therefore height.
        Direction::Vertical => {
            for &child in &normal {
                let (m, width_intent) = {
                    let n = arena.get(child);
                    (n.style.margin, n.style.width)
                };
                let intrinsic_cross = if width_intent.is_fit() || width_intent.is_fold() {
                    // Fit cross clamps to the content box: an ancestor boundary
                    // reaches every descendant, so fit children wrap lines
                    // instead of widening past the parent (unbounded parents
                    // probe unbounded, which is max-content by definition).
                    // Fold reports min-content here for the same reason: it
                    // must never widen the parent, only fold at its box.
                    let probe = Constraints::loose(content_w, f32::INFINITY);
                    compute_intrinsic_with_constraints(arena, child, probe, false).width
                } else {
                    0.0
                };
                let (content, offset) = resolve_child_cross(
                    align,
                    content_w,
                    width_intent,
                    intrinsic_cross,
                    CrossMargins {
                        start: m.left,
                        end: m.right,
                    },
                );
                cross_content.push(content);
                cross_offset.push(pad.left + offset);

                // Height is measured against the final width, never the parent width.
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
                desired_main.push(d.height + n.style.margin.vertical());
                // Fold absorbs leftover like Fill on the main axis: it folds
                // at whatever share it is given instead of sitting at
                // min-content.
                is_fills.push(n.style.height.is_fill() || n.style.height.is_fold());
                shrinks.push(n.style.shrink);
                margins.push(n.style.margin.vertical());
                min_mains.push(block_floor);
            }
        }
        // Width (main) is allocated first; height (cross) wraps at the assigned width.
        Direction::Horizontal => {
            for &child in &normal {
                let d = compute_child_desired(
                    arena,
                    child,
                    Constraints::loose(content_w, content_h),
                    Some(content_w),
                    Some(content_h),
                );
                let is_fold = arena.get(child).style.width.is_fold();
                let margin_h = arena.get(child).style.margin.horizontal();
                // Fold yields to its siblings unconditionally: it can always
                // fold (emergency mid-word breaks), so no content floor may
                // inflate it past its assigned share. Without this the floor
                // (longest word) wins over the share via `max(per_fill,
                // floor)` and unspaced words never fold — it overflows on
                // one line instead.
                let inline_floor = if is_fold {
                    margin_h
                } else {
                    compute_min_size(arena, child, Direction::Horizontal) + margin_h
                };
                let n = arena.get(child);
                desired_main.push(d.width + n.style.margin.horizontal());
                // Fold absorbs leftover like Fill (see the vertical branch).
                is_fills.push(n.style.width.is_fill() || n.style.width.is_fold());
                shrinks.push(n.style.shrink);
                margins.push(n.style.margin.horizontal());
                min_mains.push(inline_floor);
                cross_content.push(0.0);
                cross_offset.push(0.0);
            }
        }
    }

    // Wrapping containers place line-by-line (rows) or column-by-column instead
    // of the single-line path below. Unbounded wrapping degrades to single-line:
    // with no boundary there is nothing to break against.
    let wrapped_h = dir == Direction::Horizontal && wrapping && content_w.is_finite();
    let wrapped_v = dir == Direction::Vertical && wrapping && content_h.is_finite();
    // End of the flow along the main axis: collapsed (zero-size) nodes slot
    // here so they can grow back in place.
    let flow_end: f32;
    if wrapped_h {
        flow_end = layout_wrapped_horizontal(
            arena,
            WrapLayout {
                normal: &normal,
                desired: &desired_main,
                is_fill: &is_fills,
                shrink: &shrinks,
                margins: &margins,
                min_sizes: &min_mains,
                content_w,
                content_h,
                pad,
                align,
                dist,
                gap_main,
                gap_cross,
            },
            result,
            node_abs,
        );
    } else if wrapped_v {
        flow_end = layout_wrapped_vertical(
            arena,
            WrapLayout {
                normal: &normal,
                desired: &desired_main,
                is_fill: &is_fills,
                shrink: &shrinks,
                margins: &margins,
                min_sizes: &min_mains,
                content_w,
                content_h,
                pad,
                align,
                dist,
                gap_main,
                gap_cross,
            },
            result,
            node_abs,
        );
    } else {
        let plan = allocate_main_axis(
            avail_main,
            gap,
            dist,
            &MainAxisItems {
                desired: &desired_main,
                is_fill: &is_fills,
                shrink: &shrinks,
                margins: &margins,
                min_sizes: &min_mains,
            },
        );

        if dir == Direction::Horizontal {
            for (i, &child) in normal.iter().enumerate() {
                let assigned_w = (plan.sizes[i] - margins[i]).max(0.0);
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
                } else {
                    0.0
                };
                let (content, offset) = resolve_child_cross(
                    align,
                    content_h,
                    height_intent,
                    intrinsic_cross,
                    CrossMargins {
                        start: m.top,
                        end: m.bottom,
                    },
                );
                cross_content[i] = content;
                cross_offset[i] = pad.top + offset;
            }
        }

        let total_used = if !plan.sizes.is_empty() {
            plan.sizes.iter().sum::<f32>() + (plan.sizes.len() - 1) as f32 * plan.gap_px
        } else {
            0.0
        };

        let mut cursor = match dist {
            Distribution::Center if avail_main.is_finite() => {
                ((avail_main - total_used) * 0.5).max(0.0)
            }
            Distribution::End if avail_main.is_finite() => (avail_main - total_used).max(0.0),
            _ => 0.0,
        };

        for (i, &child) in normal.iter().enumerate() {
            let main_alloc = plan.sizes[i];
            let main_m_start = {
                let n = arena.get(child);
                match dir {
                    Direction::Horizontal => n.style.margin.left,
                    Direction::Vertical => n.style.margin.top,
                }
            };
            let content_cross = cross_content[i].max(0.0);
            let offset_cross = cross_offset[i];
            let main_len = (main_alloc - margins[i]).max(0.0);

            let rect = match dir {
                Direction::Horizontal => ResolvedRect::new(
                    pad.left + cursor + main_m_start,
                    offset_cross,
                    main_len,
                    content_cross,
                ),
                Direction::Vertical => ResolvedRect::new(
                    offset_cross,
                    pad.top + cursor + main_m_start,
                    content_cross,
                    main_len,
                ),
            };

            cursor += main_alloc + plan.gap_px;
            place_child(arena, child, rect);
            layout_node_full(
                arena,
                child,
                Constraints::tight(rect.width, rect.height),
                result,
                node_abs,
            );
        }
        flow_end = cursor;
    } // end single-line placement

    // Collapsed nodes hold a zero-sized slot at the end of the flow so they can grow back in place.
    for &child in &collapsed {
        let rect = match dir {
            Direction::Vertical => ResolvedRect::new(pad.left, pad.top + flow_end, 0.0, 0.0),
            Direction::Horizontal => ResolvedRect::new(pad.left + flow_end, pad.top, 0.0, 0.0),
        };
        place_child(arena, child, rect);

        // A collapsed node contributes no size. This used to measure the interior anyway while
        // an animated render box was still away from zero, so that content could be clipped away
        // rather than vanish; with no second box there is nothing to clip against, so a collapse
        // is a real collapse.
        let (cw, ch) = (0.0, 0.0);
        layout_node_full(arena, child, Constraints::tight(cw, ch), result, node_abs);
    }

    for &child in &absolute {
        let d = compute_child_desired(
            arena,
            child,
            Constraints::loose(content_w, content_h),
            Some(content_w),
            Some(content_h),
        );
        let slot =
            resolve_absolute_child(arena.get(child), content_w, content_h, d.width, d.height);
        // Absolute children anchor to the padding box: the slot resolves in
        // content space, then shifts by the padding origin.
        let rect = ResolvedRect::new(pad.left + slot.x, pad.top + slot.y, slot.width, slot.height);
        place_child(arena, child, rect);
        layout_node_full(
            arena,
            child,
            Constraints::tight(rect.width, rect.height),
            result,
            node_abs,
        );
    }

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
        // The root recomputes on every window resize; attributing it would drown the
        // "what below the root recomputed" signal, so only the flag is kept.
        result.mark_laid_out();
    } else {
        result.record_recomputed(abs_rect);
    }
    if is_boundary && !is_root {
        result.record_boundary(abs_rect);
    }
}

fn resolve_node_bounds(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
) -> (f32, f32) {
    let node = arena.get(node_id);
    let (w_size, h_size) = (node.style.width, node.style.height);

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
        let mut width_intrinsic: Option<crate::foundation::IntrinsicSize> = None;
        if w_size.is_fit() {
            let intrinsic = compute_intrinsic(arena, node_id, constraints, false);
            w = intrinsic.width.min(constraints.max_width);
            width_intrinsic = Some(intrinsic);
        }
        // Height sizes the box (wrapped role): re-measure at the resolved width
        // so a capped fit container reports wrapped height, not single-line
        // height. Fast path: when the unwrapped width already fits, no wrap
        // occurred and the item probe's height is final — this keeps
        // non-wrapping layouts at exactly one shaping pass, as before.
        if h_size.is_fit() {
            let reused = width_intrinsic
                .filter(|i| i.width <= w + 0.01)
                .map(|i| i.height);
            match reused {
                Some(h_full) => {
                    h = h_full.min(constraints.max_height);
                }
                None => {
                    let height_constraints = Constraints {
                        min_width: 0.0,
                        max_width: if w.is_finite() { w.max(0.0) } else { w },
                        min_height: 0.0,
                        max_height: constraints.max_height,
                    };
                    let wrapped = compute_intrinsic(arena, node_id, height_constraints, true);
                    h = wrapped.height.min(constraints.max_height);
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

    (w.max(0.0), h.max(0.0))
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
