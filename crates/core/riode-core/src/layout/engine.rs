// Single responsibility: Coordination and execution of the layout pipeline passes.

use smallvec::SmallVec;

use super::allocate_absolute::{clamp_into, report_oversized, resolve_absolute_child};
use super::allocate_cross::{
    child_alignment, child_justification, justified_offset, resolve_child_cross, CrossMargins,
};
use super::allocate_main::{allocate_main_axis, MainAllocPlan, MainAxisItems};
use super::baseline;
use super::desired::{compute_child_desired, refit_leaf_to_width};
use super::grid::{self, Grid, Want};
use super::imports::*;
use super::intrinsics;
use super::masonry;
use super::measure::compute_intrinsic;
use super::placement_order;
use super::prepare::{self, prepare_axis, AxisInput, AxisPrep};
use super::report::LayoutResult;
use super::share;
use super::tracks::{self, Resolved};
use super::wrap::{layout_wrapped, Sense, WrapLayout};
use crate::dsl::boundary::Boundary;
use crate::dsl::place;
use crate::foundation::{Anchors, Camera, WorldPoint};

/// Publishes the space a box was offered into its `@available` axis, when it declares one.
///
/// Written only when the value **changes**, for the reason the whole pass is cheap: a write per frame
/// would dirty the tree it is measuring and the layout would never settle. A changed offer marks the
/// node interaction-dirty, whose meaning is already "this node's state moved, re-run its
/// subscribers" — so the props that gate on `@available` re-resolve next frame, and the frame after
/// that sees the same offer and settles.
fn publish_available(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    pad: Padding,
) {
    let Some(axes) = arena.axes_of(node_id).map(|axes| axes.handle.clone()) else {
        return;
    };
    // The containing block's inline size, which is the offer: a share in the padding is taken of
    // the width the box was given, never of its own resolved width (the loop `Available` exists to
    // avoid).
    let against = Some(constraints.max_width);
    let offer = Available::of(
        (constraints.max_width, constraints.max_height),
        (pad.horizontal(against), pad.vertical(against)),
    );
    if axes.read::<Available>("available") == Some(offer) {
        return;
    }
    axes.write("available", offer);
    // Recorded, not just marked: a mark made from inside layout is discarded with the rest of the
    // commit's marks, and this is the one that has to survive to the next frame (see
    // `TreeArena::offer_changed`).
    arena.offer_changed.push(node_id);
    arena.mark_dirty(node_id, DirtyFlags::INTERACTION);
}

/// Assigns a child's slot rect, marking it for layout when the slot changed.
///
/// A repositioned child must re-resolve: its own descendants derive positions from
/// it, and the cached layout path returns without descending. Without the mark,
/// grandchildren keep stale rects after ancestor reallocations (ghost glyphs after
/// sibling churn, surviving even resizes). Unchanged slots keep the cache fast
/// path; the mark fires only on actual change, so layout still reaches fixpoint.
pub(crate) fn place_child(arena: &mut TreeArena, child: NodeId, rect: ResolvedRect) {
    // The bounds win over the split. The *desire* is clamped in the measure pass, so the parent
    // already distributed against a clamped size; this catches what allocation imposed afterwards —
    // a `fill` handed more than its `max_w`, a line band shorter than its `min_h`.
    let flex = arena.get(child).style.flex();
    let rect = ResolvedRect::builder()
        .x(rect.x)
        .y(rect.y)
        .width(flex.clamp_width(rect.width))
        .height(flex.clamp_height(rect.height))
        .build();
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
        // nothing) invalidates cached absolute transforms and moves the pixels
        // this box already put on screen: one door reports both.
        arena.set_resolved_rect(child, rect);
        // The move is only knowable here, before the old origin is gone: hand
        // it to the builtin FLIP, which seeds the offset the box is drawn at
        // while layout catches up (`roadmap/animation-triggers.md`).
        arena.seed_layout_offset(child, prev.x - rect.x, prev.y - rect.y);
    }
}

#[inline(always)]
/// A node's own absolute origin, from the origin of the box it was placed against.
///
/// Every `resolved_rect` is stated relative to its parent — with one exception. A `fixed` box is
/// placed against the *window*, and stored as `slot - parent_abs` so the field keeps that promise
/// (`place_absolute`); the origin its caller hands down is therefore already its own. Adding its rect
/// to that again is how a fixed box came to report an absolute rect twice as far from the corner as
/// it was drawn.
///
/// The readers of `absolute_rect` are the ones that cannot walk: the accessibility tree's bounds, the
/// inspector's row, the layout report's subtrees, and `engine.absolute_rect(key)` in a probe. Hit
/// testing, damage and everything that reads *another* box's rect go through
/// `node_absolute_layout_rect`, which accumulates transforms and was always right — which is why this
/// went unnoticed while every click still landed.
fn absolute_origin(node: &LayoutNode, parent_abs: Point) -> Point {
    if node.style.position == Position::Fixed {
        return parent_abs;
    }
    Point::new(
        parent_abs.x + node.resolved_rect.x,
        parent_abs.y + node.resolved_rect.y,
    )
}

pub(crate) fn layout_node_full(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
    result: &mut LayoutResult,
    parent_abs: Point,
) {
    let _component_layout_span =
        component_work_span(arena.get(node_id).component_owner.as_ref(), "layout");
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
            let final_rect = ResolvedRect::builder()
                .x(prev.x)
                .y(prev.y)
                .width(cached.width)
                .height(cached.height)
                .build();
            if final_rect != prev {
                arena.set_resolved_rect(node_id, final_rect);
            }
            if arena.parent(node_id).is_some() {
                let origin = absolute_origin(arena.get(node_id), parent_abs);
                let abs_rect = ResolvedRect::builder()
                    .x(origin.x)
                    .y(origin.y)
                    .width(cached.width)
                    .height(cached.height)
                    .build();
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
pub(crate) struct ChildBuckets {
    pub(crate) normal: SmallVec<[NodeId; 8]>,
    absolute: SmallVec<[NodeId; 2]>,
    collapsed: SmallVec<[NodeId; 2]>,
}

pub(crate) fn classify_children(arena: &TreeArena, node_id: NodeId) -> ChildBuckets {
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
        content: (content_w, content_h),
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
            weight: &prep.weights,
            margins: &prep.margins,
            min_sizes: &prep.min_mains,
            stated: Some(&prep.stated),
            claims: Some(&prep.claims),
        },
    );
    let mut cross_content = prep.cross_content.clone();
    let mut cross_offset = prep.cross_offset.clone();
    if dir == Direction::Horizontal {
        for (i, &child) in normal.iter().enumerate() {
            let assigned_w = (plan.sizes[i] - prep.margins[i]).max(0.0);
            let (m, height_intent) = {
                let n = arena.get(child);
                (n.style.margin.resolved(Some(content_w)), n.style.height)
            };
            let intrinsic_cross = if height_intent.measures_content() {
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
            let align = child_alignment(arena, child, align);
            let (content, offset) = resolve_child_cross(
                align,
                content_h,
                height_intent,
                intrinsic_cross,
                CrossMargins {
                    start: m.top.points().get(),
                    end: m.bottom.points().get(),
                },
            );
            cross_content[i] = content;
            cross_offset[i] = pad.top.points().get() + offset;
        }
        // Then the one alignment that could not be answered per child: a baseline is inside the box,
        // so the line has to know every child's metric before the first of them can move.
        if let Some(line) = baseline::group(arena, align, normal, &cross_content, Some(content_w)) {
            for (i, offset) in baseline::offsets(arena, align, normal, &cross_content, line) {
                cross_offset[i] = pad.top.points().get() + offset;
            }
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
            content_w,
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
    /// The container's content width: the inline size a share in a child's margin is taken of.
    content_w: f32,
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
        content_w,
        plan,
        prep,
        cross_content,
        cross_offset,
        mut cursor,
    } = place;
    for (i, &child) in normal.iter().enumerate() {
        let main_alloc = plan.sizes[i];
        let main_box = plan.boxes[i];
        let main_m_start = {
            let margin = arena.get(child).style.margin.resolved(Some(content_w));
            match dir {
                Direction::Horizontal => margin.left.points().get(),
                Direction::Vertical => margin.top.points().get(),
            }
        };
        let content_cross = cross_content[i].max(0.0);
        let offset_cross = cross_offset[i];
        let main_len = (main_box - prep.margins[i]).max(0.0);
        // Where the box sits inside the room the line gave it: `self-justify` moves a box narrower
        // than its allocation, which is a box that claimed the line's leftover or one the allocator
        // handed more than it asked for.
        let main_start =
            cursor + justified_offset(child_justification(arena, child), main_alloc, main_box);
        let rect = match dir {
            Direction::Horizontal => ResolvedRect::builder()
                .x(pad.left.points().get() + main_start + main_m_start)
                .y(offset_cross)
                .width(main_len)
                .height(content_cross)
                .build(),
            Direction::Vertical => ResolvedRect::builder()
                .x(offset_cross)
                .y(pad.top.points().get() + main_start + main_m_start)
                .width(content_cross)
                .height(main_len)
                .build(),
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
            Direction::Vertical => ResolvedRect::builder()
                .x(pad.left.points().get())
                .y(pad.top.points().get() + flow_end)
                .width(0.0)
                .height(0.0)
                .build(),
            Direction::Horizontal => ResolvedRect::builder()
                .x(pad.left.points().get() + flow_end)
                .y(pad.top.points().get())
                .width(0.0)
                .height(0.0)
                .build(),
        };
        place_child(arena, child, rect);
        layout_node_full(arena, child, Constraints::tight(0.0, 0.0), result, node_abs);
    }
}

struct AbsoluteBox {
    content: (f32, f32),
    pad: Padding,
    /// The base a world placement is measured from — the parent's, when the parent is a plane.
    ///
    /// `None` for every box that is not inside a plane: there is no camera to rebase against, so an
    /// `f64` placement keeps only what `f32` can hold, which is the honest answer rather than a
    /// second, hidden convention.
    rebase: Option<WorldPoint>,
}

/// The anchors a stated `f64` placement resolves to: its corner, rebased, less the parent's padding.
///
/// An inset is stated in the parent's content box, so the padding is subtracted here and added back
/// by `place_absolute` — which is what makes a `<node x=0>` land on the plane's corner rather than on
/// its padding, exactly as `left=0` would.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a box is stored in f32; the world magnitude was subtracted in f64 just above"
)]
fn world_insets(
    world: crate::dsl::placement::WorldPlacement,
    rebase: Option<WorldPoint>,
    pad: Padding,
) -> Anchors {
    let at = match rebase {
        Some(base) => WorldPoint::new(world.at.x - base.x, world.at.y - base.y),
        None => world.at,
    };
    Anchors {
        left: Some(at.x as f32 - pad.left.points().get()),
        top: Some(at.y as f32 - pad.top.points().get()),
        ..Anchors::default()
    }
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
    // Declaration order is not placement order: one absolute box can read another's geometry, so the
    // bucket is walked by what each child reads — a box lands after the boxes it names, and a loop is
    // withheld and reported instead of drifting a frame at a time. See `placement_order`.
    let order = placement_order::resolve(arena, absolute);
    placement_order::report(arena, &order);
    for &child in &order.sequence {
        let fixed = arena.get(child).style.position == Position::Fixed;
        // A fixed box measures and anchors against the WINDOW surface, not the
        // parent's content box — so both the desired size and the anchor
        // resolution use the window dims (T3.2).
        let (bw, bh) = if fixed {
            arena.window_size()
        } else {
            (content_w, content_h)
        };
        let d = compute_child_desired(arena, child, Constraints::loose(bw, bh), Some(bw), Some(bh));
        // An inset is stated in the space the box is placed in — the parent's content box for an
        // absolute box, the window for a fixed one — while a reading arrives in window coordinates,
        // so this is the one conversion between the two.
        let origin = if fixed {
            Point::ZERO
        } else {
            Point::new(
                node_abs.x + pad.left.points().get(),
                node_abs.y + pad.top.points().get(),
            )
        };
        // A followed coordinate is read out of the tree being placed, not out of the published
        // snapshot: the snapshot is filled *after* the pass, so reading it here would answer `None`
        // for every box — nothing would follow anything. Placing the flow first (above) and the
        // absolute children here means a target declared earlier is already measured, which is what
        // makes `left={trigger.right()}` land in the same frame as the trigger.
        // A `<node>` states its placement in `f64`, and this is where that is spent: the plane's base
        // is subtracted while both sides are still `f64`, and only the residual is truncated to the
        // `f32` the box is stored in. Truncating first would round at the size of the document.
        let world = arena.get(child).style.world;
        let insets = match world {
            Some(world) => world_insets(world, if fixed { None } else { bx.rebase }, pad),
            None => {
                let node =
                    |of: &ElementRef| of.node_id().map(|id| arena.node_absolute_layout_rect(id));
                let (w, h) = arena.window_size();
                let read = place::Reads {
                    node: &node,
                    surface: ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(w)
                        .height(h)
                        .build(),
                };
                arena.get(child).style.insets.anchors_in(origin, read)
            }
        };
        let slot = resolve_absolute_child(
            arena.get(child),
            insets,
            (bw, bh),
            (d.width.get(), d.height.get()),
        );
        // `resolved_rect` is parent-local: a fixed slot lives in window coords,
        // so store `slot - parent_abs` and descend with the window-anchored
        // origin as the subtree's parent_abs — the child's absolute_rect then
        // lands on the window surface.
        let (mut rect, child_abs) = if fixed {
            (
                ResolvedRect::builder()
                    .x(slot.x - node_abs.x)
                    .y(slot.y - node_abs.y)
                    .width(slot.width)
                    .height(slot.height)
                    .build(),
                Point::new(slot.x, slot.y),
            )
        } else {
            (
                ResolvedRect::builder()
                    .x(pad.left.points().get() + slot.x)
                    .y(pad.top.points().get() + slot.y)
                    .width(slot.width)
                    .height(slot.height)
                    .build(),
                node_abs,
            )
        };
        // `within=` is checked last, in window coordinates, because keeping a box inside a region
        // needs its measured size — a fact no coordinate states. The boundary is another box's rect or
        // the window's, and a box too big for it keeps its leading edge and files one incident, the
        // same sticky rule an oversized anchored box already follows.
        if let Some(boundary) = arena.get(child).style.within.clone() {
            let region = match &boundary {
                Boundary::Window => {
                    let (w, h) = arena.window_size();
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(w)
                        .height(h)
                        .build()
                }
                Boundary::Box(of) => of
                    .node_id()
                    .map_or(ResolvedRect::ZERO, |id| arena.node_absolute_layout_rect(id)),
            };
            // The box's own position in window coordinates — the space a region is stated in. A fixed
            // slot is already there; an absolute one is parent-local and needs the parent's origin.
            let abs = if fixed {
                child_abs
            } else {
                Point::new(node_abs.x + rect.x, node_abs.y + rect.y)
            };
            let kept = clamp_into(abs, (rect.width, rect.height), region);
            report_oversized(child, &boundary, (rect.width, rect.height), region);
            rect.x = kept.x - node_abs.x;
            rect.y = kept.y - node_abs.y;
        }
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
    /// See [`LayoutResult::subtree_mark`]: where this node's descendants begin in the report.
    subtree_mark: usize,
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
        subtree_mark,
        result,
    } = input;
    let prev = arena.get(node_id).resolved_rect;
    let final_rect = ResolvedRect::builder()
        .x(prev.x)
        .y(prev.y)
        .width(w)
        .height(h)
        .build();
    let is_boundary = arena.get(node_id).is_layout_boundary();
    let is_root = arena.parent(node_id).is_none();
    let abs_rect = ResolvedRect::builder()
        .x(node_abs.x)
        .y(node_abs.y)
        .width(w)
        .height(h)
        .build();
    if arena.get(node_id).resolved_rect != final_rect {
        arena.set_resolved_rect(node_id, final_rect);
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
        result.record_recomputed(abs_rect, subtree_mark);
    }
    if is_boundary && !is_root {
        result.record_boundary(abs_rect);
    }
    // A container's overflow count is known while its plan is made, before its own box is; the record
    // waits here, where the box exists.
    result.resolve_overflow(node_id, abs_rect);
}

/// A container's tracks and the occupancy plan they imply — one value, because the plan is derived
/// from the same list the tracks are and neither means anything without the other.
struct Partitioned {
    tracks: Resolved,
    grid: Grid,
}

/// The container's partition for this pass — or `None` when it stated no track list on its own axis.
///
/// A track list on the flow's own axis forces the band path on even with wrap off, because a track
/// count IS a partition statement (T4.3). Which list that is depends on the axis: `cols` on a
/// `<row>`, `rows` on a `<col>`. The other axis's list states cross-axis tracks, which the band pass
/// resolves against its own bands.
///
/// The count is read from the content box, so `repeat(auto, …)` follows the width and a resize
/// reflows. An axis nobody bounded still resolves a *written* count; only the derived one needs the
/// space, and `TrackList::expanded` answers a single track without it.
#[allow(clippy::too_many_arguments)]
fn resolve_partition(
    arena: &mut TreeArena,
    normal: &[NodeId],
    dir: Direction,
    cols: Option<&TrackList>,
    rows: Option<&TrackList>,
    content: (f32, f32),
    gap_main: f32,
    gap_cross: f32,
    window: (f32, f32),
    distribution: Distribution,
    prep: &AxisPrep,
    wants: &[Want],
    pack: Pack,
) -> Option<Partitioned> {
    let (list, extent) = match dir {
        Direction::Horizontal => (cols?, content.0),
        Direction::Vertical => (rows?, content.1),
    };
    let available = extent.is_finite().then_some(extent);
    let expanded = list.expanded(available, gap_main);
    // How many tracks the container stated *across* the flow — the bound a child past it overflows.
    // Read from the other axis's list with the other axis's extent, which is the same expansion the
    // band pass will do, so the count and the bands cannot disagree.
    let (cross_list, cross_extent) = match dir {
        Direction::Horizontal => (rows, content.1),
        Direction::Vertical => (cols, content.0),
    };
    let cross_available = cross_extent.is_finite().then_some(cross_extent);
    let bound = cross_list.map(|list| list.expanded(cross_available, gap_cross).len());
    // Who sits where, before anything is sized: a `fit` track reads the children that land in it, so
    // the plan has to exist first. The order is the whole of the grid's dependency.
    let grid = grid::plan(expanded.len(), bound, wants, pack);
    let places: SmallVec<[(usize, usize); 8]> = (0..prep.desired_main.len())
        .map(|item| {
            let place = grid.place(item);
            (place.main, place.main_span)
        })
        .collect();
    // The child's outer main size, which the track reads rather than measuring anything again.
    let own: SmallVec<[f32; 8]> = (0..prep.desired_main.len())
        .map(|item| (prep.desired_main[item] - prep.margins[item]).max(0.0))
        .collect();
    // The readings this list asks for, and no others: the preferred one is already in `own`, the
    // minimum is the floor the prep pass took, and only a `fit(max)` track needs a measurement of its
    // own. A list that names no end of the content therefore costs exactly what it did before.
    let min_own: Option<SmallVec<[f32; 8]>> =
        tracks::reads_any(&expanded, Intrinsic::Min).then(|| {
            (0..prep.desired_main.len())
                .map(|item| (prep.min_mains[item] - prep.margins[item]).max(0.0))
                .collect()
        });
    let max_own: Option<SmallVec<[f32; 8]>> = tracks::reads_any(&expanded, Intrinsic::Max)
        .then(|| prepare::max_mains(arena, normal, dir, content));
    let measured = intrinsics::spread(
        &expanded,
        &places,
        intrinsics::Offers {
            min: min_own.as_deref(),
            preferred: &own,
            max: max_own.as_deref(),
        },
        gap_main,
    );
    let tracks = tracks::resolve(
        &expanded,
        tracks::TrackInput {
            window,
            available,
            gap: gap_main,
            intrinsic: measured.as_intrinsics(),
            distribution,
        },
    );
    Some(Partitioned { tracks, grid })
}

/// Hands the placement to the wrapped pass, which needs the prepared axis and the partition in the
/// same shape.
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
    /// The resolved tracks and the plan, on the flow's own axis. `None` — the flow partitions by
    /// content.
    partition: Option<&'a Partitioned>,
    /// The list stated across the flow (`rows` on a `<row>`, `cols` on a `<col>`). Resolved by the
    /// band pass, because a `fit` cross track reads the bands' own heights.
    cross: Option<&'a TrackList>,
    /// The size of every cross track past that list (`auto-rows` on a `<row>`, `auto-cols` on a
    /// `<col>`). `None` — implicit tracks are content-sized.
    implicit: Option<&'a Track>,
    content_dist: Option<Distribution>,
    /// The window, for the `vw`/`vh` family a cross track may state.
    window: (f32, f32),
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
        partition,
        cross,
        implicit,
        content_dist,
        window,
    } = flow;
    let layout = WrapLayout {
        normal,
        desired: &prep.desired_main,
        is_fill: &prep.is_fills,
        weight: &prep.weights,
        margins: &prep.margins,
        min_sizes: &prep.min_mains,
        stated: &prep.stated,
        claims: &prep.claims,
        content_w,
        content_h,
        pad,
        align,
        dist,
        gap_main,
        gap_cross,
        tracks: partition.map(|partition| &partition.tracks),
        grid: partition.map(|partition| &partition.grid),
        cross,
        implicit,
        window,
        content: content_dist,
    };
    layout_wrapped(
        arena,
        layout,
        result,
        node_abs,
        Sense::of(if horizontal {
            Direction::Horizontal
        } else {
            Direction::Vertical
        }),
    )
}

/// Files what a container could not honour about its children's placement.
///
/// Silence is the one answer this must not give: an `at=` that lost its cell, and an `at=` on a
/// container that states no tracks, both look exactly like a layout that worked. The registry
/// collapses repeats, so a view that states the same conflict every frame costs one record.
fn report_placement(
    node_id: NodeId,
    partition: Option<&Partitioned>,
    slots: &[Slot],
    result: &mut LayoutResult,
) {
    let Some(partition) = partition else {
        if slots.iter().any(|slot| !slot.is_auto()) {
            crate::runtime::incident::note(
                crate::runtime::incident::IncidentKind::Parse,
                "layout",
                "`span=`/`at=` on a child whose container states no tracks: a slot needs \
                 `cols=`/`rows=` on the parent, and was ignored",
            );
        }
        return;
    };
    for &(item, refusal) in partition.grid.refusals() {
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Parse,
            "layout",
            format!(
                "child {item}'s placement was refused — {} — and it was placed by the cursor instead",
                refusal.reason()
            ),
        );
    }
    // Layout overflow, said once per container rather than once per child: the count is the fact, and
    // the four overflow facts are separate (`layout/report.rs`). Nothing grows a track the container
    // did not state — the extra line paints outside the box, which is what `clip` crops and
    // `<scroll>` turns into a viewport, and neither of those is this number's decision.
    let overflowed = partition.grid.overflowed();
    if overflowed > 0 {
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Parse,
            "layout",
            format!(
                "{overflowed} child(ren) past the tracks stated across this flow: layout overflow is \
                 not a track the container owns"
            ),
        );
        result.note_overflow(node_id, overflowed);
    }
    // Visual order against the tree's order. `pack=` and `at=` are allowed to move a box, and the
    // accessibility tree keeps declaration order, so a divergence is a fact the author should be able
    // to see rather than infer from a focus ring landing somewhere unexpected.
    let displaced = partition.grid.displaced();
    if displaced > 0 {
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Parse,
            "layout",
            format!(
                "{displaced} child(ren) sit in a different order than declared; focus and the \
                 accessibility tree keep declaration order"
            ),
        );
    }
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
    // Where this node's own subtree starts in the report, taken before anything below it runs: the
    // eviction at the end of this pass may only look at what this node placed, never at the frame.
    let subtree_mark = result.subtree_mark();
    let (w, h) = resolve_node_bounds(arena, node_id, constraints);
    let resize_window = arena.resize_window_active();
    refit_leaf_to_width(arena, node_id, w, resize_window);
    // A share in a padding is a fraction of the *containing block's* inline size, which is the parent's
    // content width — not the offer this box was given, because a box that states `w=100` inside a
    // 400-wide parent is offered 100 and is still in a 400-wide block. The parent has already
    // resolved its own content box this pass, so the fact is one read away.
    //
    // Resolved once, here: every pass below reads the same four numbers, so no two of them can
    // disagree about what `p="10%"` means.
    let against = arena
        .parent(node_id)
        .map(|parent| arena.get(parent).state.core.content_width);
    let pad = arena.get(node_id).style.padding.resolved(against);
    // Recorded for the passes that cannot name the containing block: paint (a text run is shaped
    // inside the content box) and this node's own children, whose block is this content box.
    {
        let state = &mut arena.get_mut(node_id).state.core;
        state.used_padding = pad;
        state.content_width = (w - pad.horizontal(against)).max(0.0);
    }
    let (content_w, content_h) = (
        (w - pad.horizontal(against)).max(0.0),
        (h - pad.vertical(against)).max(0.0),
    );
    // The room this box was *offered*, published before anything it gates resolves.
    //
    // A responsive condition asks this and nothing else, so the fact has to exist before the tracks
    // it decides do: the offer is the parent's ceiling minus this box's own padding, which is
    // pre-resolution by construction — reading the box's own width instead would be the feedback
    // loop the axis exists to avoid (`foundation::Available`).
    publish_available(arena, node_id, constraints, pad);
    let ChildBuckets {
        normal,
        absolute,
        collapsed,
    } = classify_children(arena, node_id);
    let (dir, gap, align, dist, wrap, pack, cols, rows, auto_cols, auto_rows, content) = {
        // The style is borrowed for one read and the config owns its tracks, so the fields this
        // pass needs are taken out of a clone rather than borrowed out of the arena — the arena is
        // mutable again two lines later.
        let l = arena.get(node_id).style.layout.clone();
        // A band list the parent resolved for a sharing group stands in for the one the author
        // would have written on the axis this box stacks along: `share-rows="product"` is a promise
        // that the parent's pass answers with `rows="40pt | 60pt | 24pt"`.
        let shared = arena
            .get(node_id)
            .style
            .sharing
            .resolved(l.direction)
            .cloned();
        let (stated_cols, stated_rows) = (l.cols.clone(), l.rows.clone());
        let (cols, rows) = match l.direction {
            Direction::Vertical => (stated_cols, shared.or(stated_rows)),
            Direction::Horizontal => (shared.or(stated_cols), stated_rows),
        };
        (
            l.direction,
            l.effective_gap(),
            l.alignment,
            l.distribution,
            l.wrap,
            l.pack,
            cols,
            rows,
            l.auto_cols,
            l.auto_rows,
            l.content,
        )
    };
    let (gap_main, gap_cross) = gap.along(dir);
    let wrapping = wrap == Wrap::Auto;
    let avail_main = match dir {
        Direction::Horizontal => content_w,
        Direction::Vertical => content_h,
    };
    let window = arena.window_size();
    let node_abs = absolute_origin(arena.get(node_id), parent_abs);
    let prep = prepare_axis(AxisInput {
        arena,
        normal: &normal,
        dir,
        content: (content_w, content_h),
        pad,
        align,
    });
    // What each child states about its parent's tracks, read once: `span=` and `at=` are item props,
    // so the plan is made of the children's styles rather than of the container's.
    let slots: SmallVec<[Slot; 8]> = normal
        .iter()
        .map(|&child| arena.get(child).style.slot)
        .collect();
    let wants = grid::wants(&slots, dir);
    // The tracks and the plan, once for the whole container: every band then reads the same cells,
    // which is what makes a partition a grid rather than a per-line coincidence.
    let partition = resolve_partition(
        arena,
        &normal,
        dir,
        cols.as_ref(),
        rows.as_ref(),
        (content_w, content_h),
        gap_main,
        gap_cross,
        window,
        dist,
        &prep,
        &wants,
        pack,
    );
    let partitioned = partition.is_some();
    report_placement(node_id, partition.as_ref(), &slots, result);
    // The sharing groups, resolved once for the whole container before any child is placed: whose
    // bands are shared, and with which extents. A child that names nothing costs one `Option` read.
    share::publish(
        arena,
        share::SharePass {
            normal: &normal,
            dir,
            cross: &prep.cross_content,
            tracks: partition.as_ref().map(|partition| &partition.tracks),
            grid: partition.as_ref().map(|partition| &partition.grid),
        },
    );
    // A written count partitions an indefinite axis; only `wrap` cannot, because a line's extent is
    // what decides where its neighbours land and the container's height depends on the wrap.
    let wrapped_h = dir == Direction::Horizontal && (wrapping || partitioned);
    let wrapped_v =
        dir == Direction::Vertical && (partitioned || (wrapping && content_h.is_finite()));
    // Masonry keeps the lanes and drops the rows, so it is the same partition with a different
    // placement. It needs lanes — a stated track list — and a sense: a `<row>` grows its columns
    // down the page, a `<col>` grows its rows across it, and the placement is one function either
    // way (`masonry::Sense`).
    // An arrangement the app owns: one call for the rects, and everything after it is the engine's
    // own placement. It replaces the whole branch chain below, because `gap`, `justify`, `items`,
    // `cols`, `rows` and `pack` are the flow's vocabulary and this box has no flow.
    let custom = arena.get(node_id).style.layout.arranger.clone();
    let masonry_lanes = match (pack, partition.as_ref()) {
        (Pack::Masonry, Some(partition)) if wrapped_h || wrapped_v => Some(partition),
        _ => None,
    };
    let flow_end = if let Some(arranger) = custom {
        super::custom::arrange(
            arena,
            super::custom::CustomArrange {
                arranger: &arranger,
                normal: &normal,
                content: (content_w, content_h),
                pad,
                dir,
                node_abs,
            },
            result,
        )
    } else if let Some(partition) = masonry_lanes {
        let sense = Sense::of(dir);
        masonry::place(
            arena,
            masonry::Masonry {
                children: &normal,
                lanes: &partition.tracks,
                wants: &wants,
                gap: gap_cross,
                pad,
                sense,
                // Across the flow: a height for a row's lanes, a width for a column's.
                extent: if wrapped_h { content_h } else { content_w },
                content_w,
            },
            result,
            node_abs,
        )
    } else if wrapped_h || wrapped_v {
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
                partition: partition.as_ref(),
                // The *other* axis's list: `rows` across a `<row>`, `cols` across a `<col>`, and
                // the implicit size for the same axis.
                cross: if wrapped_h {
                    rows.as_ref()
                } else {
                    cols.as_ref()
                },
                implicit: if wrapped_h {
                    auto_rows.as_ref()
                } else {
                    auto_cols.as_ref()
                },
                content_dist: content,
                window,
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
            rebase: arena.get(node_id).camera.map(Camera::rebase),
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
        subtree_mark,
        result,
    });
}

fn resolve_node_bounds(
    arena: &mut TreeArena,
    node_id: NodeId,
    constraints: Constraints,
) -> (f32, f32) {
    let node = arena.get(node_id);
    let flex = node.style.flex();
    // Viewport units resolve HERE, not at the style: the window is fresh every pass, so a resize
    // re-resolves a `vw`/`vh` box without a reconcile (T3.3).
    let (w_size, h_size) = (
        node.style.width.resolve_viewport(arena.window_size()),
        node.style.height.resolve_viewport(arena.window_size()),
    );

    let (mut w, mut h) = (
        resolve_axis(w_size, constraints.max_width, constraints.is_tight_width()),
        resolve_axis(
            h_size,
            constraints.max_height,
            constraints.is_tight_height(),
        ),
    );

    // A `fill` on an unbounded axis has nothing to divide and reads its content instead (`Size::
    // resolves_from_content`), which is what keeps a `fill` child from being infinite — or zero — and
    // a parent that measures it from adopting either.
    let w_measures = w_size.resolves_from_content(constraints.max_width);
    let h_measures = h_size.resolves_from_content(constraints.max_height);
    if w_measures || h_measures {
        // Width sizes the item (max-content role, then capped): a `Fit` leaf in
        // a row keeps max-content so rows shrink-to-floor or overflow exactly
        // as before — narrowing re-wraps through the tight follow-up pass.
        // Retained for the height fast path below.
        let mut width_intrinsic: Option<IntrinsicSize> = None;
        if w_measures && !constraints.is_tight_width() {
            let intrinsic = compute_intrinsic(arena, node_id, constraints, false);
            w = intrinsic.width.at_most(constraints.max_width).get();
            width_intrinsic = Some(intrinsic);
        }
        // Height sizes the box (wrapped role): re-measure at the resolved width
        // so a capped fit container reports wrapped height, not single-line
        // height. Fast path: when the unwrapped width already fits, no wrap
        // occurred and the item probe's height is final — this keeps
        // non-wrapping layouts at exactly one shaping pass, as before.
        if h_measures && !constraints.is_tight_height() {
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
            if !w_measures && h_measures && w.is_finite() {
                h = (w / ratio).min(constraints.max_height).max(0.0);
            } else if !h_measures && w_measures && h.is_finite() {
                w = (h * ratio).min(constraints.max_width).max(0.0);
            }
        }
    }

    // The bounds are the last word on this box's own size: they hold whatever intent, tight bound
    // or aspect ratio produced it, so a `max_w` is never merely advisory.
    (flex.clamp_width(w.max(0.0)), flex.clamp_height(h.max(0.0)))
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
        // Every content-measuring intent arrives here as the bound the measure already answered: this
        // is the root's box, and its size came from `compute_intrinsic`.
        Size::Fill { .. } | Size::Auto | Size::Fit | Size::FitMin | Size::FitMax | Size::Fold => {
            bound
        }
    }
}
