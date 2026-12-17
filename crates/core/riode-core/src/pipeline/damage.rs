// Single responsibility: Pure geometric damage analysis comparing visual bounds against history.

use super::imports::*;

/// Damage calculation plan containing aggregated damaged regions and removed node bounds.
#[derive(Clone, Debug, Default)]
pub(crate) struct DamagePlan {
    /// Minimal non-overlapping damage rectangles.
    pub(crate) region: DamageRegion,
    /// Screen-space bounds of nodes unmounted this frame.
    pub(crate) removed_rects: Vec<ResolvedRect>,
    /// Nodes the walk entered this frame.
    ///
    /// The damage pass's own answer to "how much of the tree did this cost": a paint-only frame
    /// walks its dirty subtrees (Fast Path 2), a laid-out frame walks from the root, and the two
    /// numbers are what tell a proportional repaint from a full one. Counted at the walk entry, so
    /// it is visits and not distinct nodes.
    pub(crate) visited_nodes: usize,
}

/// Frame-level inputs for damage resolution.
#[derive(Clone, Copy)]
pub(crate) struct DamageOptions {
    pub(crate) laid_out: bool,
    pub(crate) scale_factor: f32,
}

impl DamagePlan {
    /// Computes damage regions, skipping un-mutated subtrees in O(M) when layout is clean.
    #[tracing::instrument(skip_all)]
    pub(crate) fn compute(
        arena: &mut TreeArena,
        root: NodeId,
        removed_bounds: Vec<ResolvedRect>,
        dirty_nodes: &[NodeId],
        options: DamageOptions,
    ) -> Self {
        let DamageOptions {
            laid_out,
            scale_factor,
        } = options;
        let mut plan = Self {
            region: DamageRegion::new(),
            removed_rects: removed_bounds,
            visited_nodes: 0,
        };

        for removed in &plan.removed_rects {
            plan.region.push(*removed);
        }

        // Fast Path 1: Idle frame (no nodes dirtied, no layout, no unmounted rects)
        if !laid_out && dirty_nodes.is_empty() && plan.removed_rects.is_empty() {
            return plan;
        }
        // Fast Path 2: Paint-only mutations walk only the dirty subtrees (O(M*K)), pushing
        // each node's previous and current bounds so a moved node damages both positions.
        //
        // The walk is clip-threaded: each dirty root starts from the clip its
        // ancestors establish (a scroll viewport's box included), so scrolled
        // or repainted content inside a clip never damages outside it.
        if !laid_out {
            for &id in dirty_nodes {
                if !arena.is_valid(id) {
                    continue;
                }
                let parent_tx = arena
                    .parent(id)
                    .map_or(Transform::IDENTITY, |p| arena.node_absolute_transform(p));
                let (root_clip, root_viewport) = ancestor_clipping(arena, id);
                resolve_spatial_and_damage(
                    arena,
                    id,
                    parent_tx,
                    SpatialContext {
                        clip: root_clip,
                        viewport: root_viewport,
                        ancestor_shifted: false,
                        scale_factor,
                    },
                    &mut plan.region,
                    &mut plan.visited_nodes,
                );
            }
            // Paint-only walk only visits dirty subtrees; ancestors were
            // marked SUBTREE_DIRTY and will recompile, but their
            // `subtree_bounds` memo (chunk bounds) would otherwise stay stale
            // until the next layout. Growth past the old bounds would then be
            // culled or clipped from the repaint.
            refresh_ancestor_bounds(arena, dirty_nodes);
            expand_nested_shifts(&mut plan);
            // Same line contract as the layout path below: per-frame damage
            // ground truth. The paint-only fast path was silent, so a
            // session's log could not show what the fast path charged.
            tracing::debug!(
                "riode: damage plan paint-only dirty_nodes={} rects={:?} shifts={:?}",
                dirty_nodes.len(),
                plan.region
                    .rects()
                    .iter()
                    .map(|r| format!("({:.0},{:.0} {:.0}x{:.0})", r.x, r.y, r.width, r.height))
                    .collect::<Vec<_>>(),
                plan.region
                    .scroll_shifts()
                    .iter()
                    .map(|s| format!(
                        "(clip {:.0},{:.0} {:.0}x{:.0} d {:.1},{:.1})",
                        s.clip.x, s.clip.y, s.clip.width, s.clip.height, s.delta.x, s.delta.y
                    ))
                    .collect::<Vec<_>>(),
            );
            return plan;
        }

        tracing::debug!(
            "riode: damage plan laid_out={} dirty_nodes={} removed={}",
            laid_out,
            dirty_nodes.len(),
            plan.removed_rects.len(),
        );

        // Layout path: Full / boundary tree resolution with hierarchical pruning
        let root_node = arena.get(root);
        let root_rect = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(root_node.resolved_rect.width)
            .height(root_node.resolved_rect.height)
            .build();
        let root_clip = if root_node.style.clip.any() {
            Some(root_node.style.clip.bound(&root_rect))
        } else {
            None
        };
        let root_viewport = if root_node.style.clip.any() && root_node.style.scrollable {
            Some(root_rect)
        } else {
            None
        };

        resolve_spatial_and_damage(
            arena,
            root,
            Transform::IDENTITY,
            SpatialContext {
                clip: root_clip,
                viewport: root_viewport,
                ancestor_shifted: false,
                scale_factor,
            },
            &mut plan.region,
            &mut plan.visited_nodes,
        );
        expand_nested_shifts(&mut plan);
        plan
    }
}
///
/// Nearest scrollable+clip ancestor of `id`: the viewport whose box the
/// damage walk threaded down. `expected` is that box (recomputed here would
/// be identical); the walk up finds its node for overlay repair. `None` when
/// the threaded box came from nowhere searchable (defensive; skips repair).
fn scroll_viewport_node(
    arena: &TreeArena,
    id: NodeId,
    expected: Option<ResolvedRect>,
) -> Option<NodeId> {
    expected?;
    let mut current = arena.parent(id);
    while let Some(parent) = current {
        let node = arena.get(parent);
        if node.style.clip.any() && node.style.scrollable {
            return Some(parent);
        }
        current = arena.parent(parent);
    }
    None
}

/// Whether `node` is `ancestor` or descends from it.
fn is_within(arena: &TreeArena, mut node: NodeId, ancestor: NodeId) -> bool {
    loop {
        if node == ancestor {
            return true;
        }
        match arena.parent(node) {
            Some(p) => node = p,
            None => return false,
        }
    }
}

/// Repairs overlay pixels a scroll blit corrupts.
///
/// The blit moves every pixel in the viewport box, but overlays (thumb, sticky — anything in the
/// viewport outside the shifted content subtree) do not move with content: the blit carries their
/// pixels by the *content's* delta while the overlay itself moves by its own rate. The difference
/// lands where neither the overlay's own damage nor the shift's strips reach — a ghost, which the
/// next blit carries further, so ghosts accumulate down the track until a full repaint clears them.
///
/// What is repainted is the overlay's whole *lane*: its extent across the shift axis and the
/// viewport's extent along it. A vertical blit never changes x, so a pixel of the overlay can only
/// ever land in its own column; repainting the column is exact, and — the point — it needs no
/// knowledge of where the overlay's pixels *were*. That number is what goes wrong: a bounds memo
/// read here is already this frame's box for a node that repainted itself, so `old + delta` lands a
/// whole delta past the band the blit actually wrote. A lane costs one overlay-shaped column of the
/// frame (a 10 px scrollbar is 1 % of it) and cannot be off by a frame.
fn repair_scroll_overlays(
    arena: &TreeArena,
    shifted: NodeId,
    viewport: NodeId,
    delta: Point,
    damage: &mut DamageRegion,
) {
    if shifted == viewport {
        // The viewport itself moved: the whole subtree moves rigidly with it,
        // so the blit is correct everywhere inside.
        return;
    }
    // Direct child of the viewport on the shifted node's path — the one
    // subtree that moves with the shift and needs no repair.
    let mut top = shifted;
    while let Some(p) = arena.parent(top) {
        if p == viewport {
            break;
        }
        top = p;
    }
    for child in arena.each_child(viewport) {
        if child == top || is_within(arena, shifted, child) {
            continue;
        }
        let lane = overlay_lane(arena, viewport, child, delta);
        if !lane.is_empty() {
            damage.push(lane);
        }
    }
}

/// The band of the viewport the blit can carry one overlay's pixels through.
///
/// The overlay's own box across the shift axis, the viewport's along it. One device pixel of slack on
/// the cross axis: the overlay's drawn edge is antialiased past its box, and a lane one texel too
/// narrow leaves exactly the sliver this repairs.
fn overlay_lane(
    arena: &TreeArena,
    viewport: NodeId,
    overlay: NodeId,
    delta: Point,
) -> ResolvedRect {
    let viewport_box = absolute_box(arena, viewport);
    let own = absolute_box(arena, overlay).union(&arena.get(overlay).state.paint.subtree_bounds);
    if delta.x != 0.0 && delta.y != 0.0 {
        // A diagonal blit carries a pixel along both axes: nothing but the whole box is safe.
        return viewport_box;
    }
    let lane = if delta.y != 0.0 {
        ResolvedRect::builder()
            .x(own.x - 1.0)
            .y(viewport_box.y)
            .width(own.width + 2.0)
            .height(viewport_box.height)
            .build()
    } else {
        ResolvedRect::builder()
            .x(viewport_box.x)
            .y(own.y - 1.0)
            .width(viewport_box.width)
            .height(own.height + 2.0)
            .build()
    };
    lane.intersect(&viewport_box)
}

/// A node's box in absolute window coordinates, from its own placement.
fn absolute_box(arena: &TreeArena, id: NodeId) -> ResolvedRect {
    let origin = arena.node_absolute_point(id);
    let rect = arena.get(id).resolved_rect;
    ResolvedRect::builder()
        .x(origin.x)
        .y(origin.y)
        .width(rect.width)
        .height(rect.height)
        .build()
}

/// Recomputes `subtree_bounds` for every ancestor of the dirty roots.
///
/// The paint-only damage path updates only the dirty subtrees, but compile
/// re-emits their ancestors (SUBTREE_DIRTY) using this memo as the chunk's
/// spatial index. Growth past the old memo would be culled from the viewport
/// and clipped out of the repaint.
fn refresh_ancestor_bounds(arena: &mut TreeArena, dirty_nodes: &[NodeId]) {
    // One pass per *ancestor*, not per dirty node, and that distinction is the whole of this
    // function's cost. Ancestor by ancestor it is O(dirty × ancestors × siblings): a page whose
    // 1 000 rows all change re-unioned the same column's 1 000 children once per row — two million
    // unions for two ancestors, which measured **21.1 ms of a 25.7 ms frame** on
    // `proportion.scenario.colour` at 1 000 rows (`frame.spatial_ns`, the damage pass). Deduplicated
    // it is two unions of a thousand children, and the value is identical: every dirty subtree is
    // already rebuilt by the walk above, so the union a parent sees does not depend on which child
    // asked for it.
    let mut pending: Vec<(u32, NodeId)> = Vec::new();
    for &id in dirty_nodes {
        // Steps up from the dirty node, so the *nearest* ancestor has the smallest distance — and the
        // nearest ancestor is the deepest one, the one whose bound has to be written first.
        let mut distance = 0;
        let mut current = arena.parent(id);
        while let Some(parent) = current {
            if !arena.is_valid(parent) {
                break;
            }
            distance += 1;
            pending.push((distance, parent));
            current = arena.parent(parent);
        }
    }
    // Sorted by id to collapse the repeats, then nearest first: a bound lifts, so a parent's value has
    // to be current before the grandparent unions it. Getting this backwards costs one frame of stale
    // ancestor bounds — pixels, not milliseconds — which is why a test pins the order.
    pending.sort_unstable_by_key(|entry| entry.1.packed());
    pending.dedup_by_key(|entry| entry.1.packed());
    pending.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    for (_, parent) in pending {
        let tx = arena.node_absolute_transform(parent);
        let own = arena.get(parent).compute_paint_bounds(&tx, None);
        let mut bounds = own;
        let kids = arena.children(parent);
        for child in kids {
            bounds = bounds.union(&arena.get(child).state.paint.subtree_bounds);
        }
        let node = arena.get_mut(parent);
        node.state.paint.subtree_bounds = bounds;
        // The union above is what this ancestor will paint from, and the aggregate the repair is a
        // consequence of was already lifted here by the door that moved the box: the memos under it
        // are current, which is the fact the prune reads.
        node.state.core.rect_epoch.commit();
    }
}

/// Expands nested same-tick shifts to full boxes.
///
/// Sequential blits compose, but overlay repair is computed pre-frame: when
/// one shift's clip contains another's, the inner repair coordinates go
/// stale under the outer blit. This is rare (two viewports scrolling one
/// frame); the outer box repaint is always correct. Single shifts — the
/// common case — keep the fast strip path untouched.
fn expand_nested_shifts(plan: &mut DamagePlan) {
    // Common case first: 0-1 shifts need no pairwise scan and no
    // allocation (the to_vec below exists only to end the borrow).
    if plan.region.scroll_shifts().len() < 2 {
        return;
    }
    let shifts = plan.region.scroll_shifts().to_vec();
    for (i, a) in shifts.iter().enumerate() {
        for (j, b) in shifts.iter().enumerate() {
            if i != j && (a.clip == b.clip || a.clip.contains_rect(&b.clip)) {
                plan.region.push(a.clip);
            }
        }
    }
}
///
/// A node's own clip is excluded from `clip` (it bounds the node's children,
/// not itself; the recursive walk threads it down via `next_clip`). The
/// viewport half exists for Fast Path 2 roots, where the walk starts mid-tree
/// and never passes the viewport node itself.
fn ancestor_clipping(arena: &TreeArena, id: NodeId) -> (Option<Clip>, Option<ResolvedRect>) {
    let mut clip: Option<Clip> = None;
    let mut viewport: Option<ResolvedRect> = None;
    let mut current = arena.parent(id);
    while let Some(parent) = current {
        let node = arena.get(parent);
        if node.style.clip.any() {
            let origin = arena.node_absolute_point(parent);
            let box_rect = ResolvedRect::builder()
                .x(origin.x)
                .y(origin.y)
                .width(node.resolved_rect.width)
                .height(node.resolved_rect.height)
                .build();
            let axes = node.style.clip;
            clip = Some(clip.map_or_else(|| axes.bound(&box_rect), |c| axes.narrow(c, &box_rect)));
            // Innermost wins: ancestors overwrite only when nothing closer set.
            if viewport.is_none() && node.style.scrollable {
                viewport = Some(box_rect);
            }
        }
        current = arena.parent(parent);
    }
    (clip, viewport)
}

#[derive(Clone, Copy)]
struct SpatialContext {
    clip: Option<Clip>,
    viewport: Option<ResolvedRect>,
    ancestor_shifted: bool,
    scale_factor: f32,
}

/// The subtrees the walk is allowed to skip, and the memo it hands back when it does.
///
/// Four facts, and each of them is one the walk would otherwise have to establish node by node:
///
/// - **the box did not move**: `last_painted_bounds` against the box this frame would paint;
/// - **its clip did not change**: clipping bounds what is drawn without moving it, so a subtree
///   under a different clip has every pixel the same and every visible extent different;
/// - **nothing under it moved**: `RectEpoch::settled`, the witness the walk cannot derive from the
///   flags, because a pure translation deliberately marks nothing (`place_child`);
/// - **nothing under it changed**: `SUBTREE_DIRTY`, which is set on every ancestor of a marked node
///   and cleared by compile, so it reads as "a write landed under here since the last frame that
///   looked". No rect witness can see a fill swap, and a swap repaints everything.
///
/// Where a subtree is skipped, its memos keep the values its last paint committed, which is
/// precisely the premise of the skip — so the next frame can skip it again.
fn prunable(
    arena: &TreeArena,
    id: NodeId,
    full: ResolvedRect,
    clip: Option<Clip>,
    ancestor_shifted: bool,
) -> Option<ResolvedRect> {
    // A blit owns every pixel inside the shift's clip, and a `fixed` box written there is the one
    // thing a shift carries that nothing else puts back: `accumulate_own_damage` damages it by right
    // on every shifted frame, so a pruned subtree would be exactly the box it stands for.
    if ancestor_shifted {
        return None;
    }
    let node = arena.get(id);
    let paint = &node.state.paint;
    if paint.last_painted_bounds != Some(full) || paint.last_painted_clip != clip {
        return None;
    }
    if node.state.core.dirty.contains(DirtyFlags::SUBTREE_DIRTY) {
        return None;
    }
    node.state
        .core
        .rect_epoch
        .settled()
        .then(|| paint.subtree_bounds)
}

/// Fails the frame when a pruned subtree was not in fact skippable.
///
/// The prune's safety argument is that the witness sees every door that moves a box, and its failure
/// mode is a *wrong picture* rather than a slow frame — a moved box keeping the pixels it left, a
/// grown one culled out of the repaint. So the claim is re-derived here the expensive way, from the
/// same geometry the walk would have computed and the same memos it would have compared against: the
/// box each node would paint, the clip it would thread, and the flag that says a write landed under
/// it. A door that moves a box without reporting itself fails this in a test instead of leaving a
/// ghost on screen, which is the only place the mistake is cheap to find.
#[cfg(debug_assertions)]
fn assert_untouched(
    arena: &TreeArena,
    id: NodeId,
    parent_tx: Transform,
    inherited_clip: Option<Clip>,
) {
    let node = arena.get(id);
    let painted = node.painted_rect();
    let local_tx = node.effective_transform();
    let mut tx = parent_tx.multiply(&Transform::from_translation(painted.x, painted.y));
    if local_tx != Transform::IDENTITY {
        tx = tx.multiply(&local_tx);
    }
    let full = node.compute_paint_bounds(&tx, None);
    let clip = match node.escapes_ancestor_clips() {
        true => None,
        false => inherited_clip,
    };
    assert!(
        node.state.paint.last_painted_bounds == Some(full),
        "damage pruned a box that moved: node {:?} paints at {:?}, its memo says {:?} \
         (epoch aggregate {}) — a geometry door skipped `note_rect_write`",
        id,
        full,
        node.state.paint.last_painted_bounds,
        node.state.core.rect_epoch.aggregate(),
    );
    assert!(
        node.state.paint.last_painted_clip == clip,
        "damage pruned a box whose clip changed: node {:?} threads {:?}, its memo says {:?}",
        id,
        clip,
        node.state.paint.last_painted_clip,
    );
    // Only where the node paints: a hidden subtree is skipped by compile without clearing the flags
    // it never looked at, so its dirt outlives the frame that made it — and it is not `SUBTREE_DIRTY`
    // on the pruned ancestor that this assertion is about, it is the claim that no *visible* pixel
    // under the subtree changed without the walk hearing about it.
    if node.contributes_paint() {
        assert!(
            !node.state.core.dirty.contains(DirtyFlags::SUBTREE_DIRTY),
            "damage pruned a subtree with a write under it: node {:?} ({:?}) is dirty {:?}",
            id,
            node.key,
            node.state.core.dirty,
        );
    }
    let next_clip = if node.style.clip.any() {
        let origin = tx.transform_point(Point::new(0.0, 0.0));
        let box_rect = ResolvedRect::builder()
            .x(origin.x)
            .y(origin.y)
            .width(painted.width)
            .height(painted.height)
            .build();
        Some(clip.map_or_else(
            || node.style.clip.bound(&box_rect),
            |c| node.style.clip.narrow(c, &box_rect),
        ))
    } else {
        clip
    };
    for child in arena.each_child(id) {
        assert_untouched(arena, child, tx, next_clip);
    }
}

fn resolve_shift(
    arena: &mut TreeArena,
    id: NodeId,
    full: ResolvedRect,
    context: SpatialContext,
    damage: &mut DamageRegion,
) -> bool {
    let node = arena.get(id);
    let dirty = node.state.core.dirty;
    let transform_only = dirty.contains(DirtyFlags::SCROLL)
        && !dirty.contains(DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
    let old = node.state.paint.last_painted_bounds;
    let (true, Some(raw_viewport), Some(old)) = (transform_only, context.viewport, old) else {
        return false;
    };
    let viewport = context
        .clip
        .map_or(raw_viewport, |clip| clip.restrict(&raw_viewport));
    if viewport.is_empty() {
        return false;
    }
    let (dx, dy) = (full.x - old.x, full.y - old.y);
    let integral = |delta: f32| {
        let device = delta * context.scale_factor;
        (device - device.round()).abs() <= 1.0e-3
    };
    if dx == 0.0 && dy == 0.0 {
        return false;
    }
    if !integral(dx) || !integral(dy) {
        damage.push(viewport);
        return true;
    }
    let covered = viewport.intersect(&viewport.shifted_by(Point::new(dx, dy)));
    let mut exposed_any = false;
    for strip in viewport.subtract(&covered) {
        let padded = strip.expand(1.0).intersect(&viewport);
        if !padded.is_empty() {
            damage.push(padded);
            exposed_any = true;
        }
    }
    if exposed_any {
        damage.push_scroll_shift(viewport, Point::new(dx, dy));
        if let Some(vp) = scroll_viewport_node(arena, id, context.viewport) {
            repair_scroll_overlays(arena, id, vp, Point::new(dx, dy), damage);
        }
    }
    true
}

struct DamageAccum<'a> {
    full: ResolvedRect,
    flow: ResolvedRect,
    clip: Option<Clip>,
    shifted: bool,
    ancestor_shifted: bool,
    subtree: ResolvedRect,
    has_children: bool,
    damage: &'a mut DamageRegion,
}

fn accumulate_own_damage(node: &LayoutNode, acc: &mut DamageAccum<'_>) {
    let old_bounds = node.state.paint.last_painted_bounds;
    let old_flow = node.state.paint.last_painted_flow;
    let is_leaf_mutation = node.kind.is_leaf()
        && (node.state.core.dirty.contains(DirtyFlags::MEASURE)
            || node.state.core.dirty.contains(DirtyFlags::LAYOUT));

    let Some(old) = old_bounds else {
        acc.damage.push(acc.full);
        return;
    };
    let self_changed = node
        .state
        .core
        .dirty
        .contains(DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
    // A box placed on the window does not travel with the page it is written in, while the blit moves
    // every pixel inside the shift's clip — so the one box a shift is *not* allowed to move is the one
    // nothing else would put back. Its dirt is beside the point (an invariant box usually has none,
    // which is how this went unseen), so it is damaged on every shifted frame by right rather than by
    // having changed: `position="fixed"` is the engine's own word for "my ancestors' scroll does not
    // apply to me" (`Position::is_fixed`, the same fact `escapes_ancestor_clips` reads in paint).
    let pinned = acc.ancestor_shifted && !acc.shifted && node.style.position.is_fixed();
    if !acc.shifted
        && (!acc.ancestor_shifted || self_changed)
        && (old != acc.full || old_flow != Some(acc.flow))
    {
        match acc.clip {
            Some(clip) => {
                acc.damage.push(clip.restrict(&old));
                acc.damage.push(clip.restrict(&acc.full));
            }
            None => {
                acc.damage.push(old);
                acc.damage.push(acc.full);
            }
        }
    } else if !acc.shifted
        && (pinned
            || node.state.core.dirty.contains(DirtyFlags::PAINT)
            || node.state.core.dirty.contains(DirtyFlags::SCROLL)
            || is_leaf_mutation
            || (acc.ancestor_shifted && self_changed))
    {
        let damage_target = if acc.has_children {
            acc.subtree
        } else {
            acc.full
        };
        match acc.clip {
            Some(clip) => acc.damage.push(clip.restrict(&damage_target)),
            None => acc.damage.push(damage_target),
        }
    }
}

fn resolve_spatial_and_damage(
    arena: &mut TreeArena,
    id: NodeId,
    parent_tx: Transform,
    context: SpatialContext,
    damage: &mut DamageRegion,
    visited: &mut usize,
) -> ResolvedRect {
    *visited += 1;
    let SpatialContext {
        clip: active_clip,
        viewport: scroll_viewport,
        ancestor_shifted,
        scale_factor,
    } = context;
    let (node_tx, clip_axes, is_scroll_viewport, painted) = {
        let node = arena.get(id);
        // The *drawn* box, not the slot: a box gliding towards its new position
        // must damage where it is painted, or every intermediate frame of the
        // glide leaves a smear behind it.
        let painted = node.painted_rect();
        let mut tx = parent_tx.multiply(&Transform::from_translation(painted.x, painted.y));
        let local_tx = node.effective_transform();
        if local_tx != Transform::IDENTITY {
            tx = tx.multiply(&local_tx);
        }
        (
            tx,
            node.style.clip,
            node.style.clip.any() && node.style.scrollable,
            painted,
        )
    };

    let node_abs = node_tx.transform_point(Point::new(0.0, 0.0));
    let full_bounds = arena.get(id).compute_paint_bounds(&node_tx, None);
    // A box placed on the window is outside the page's clips: clipping its bounds here would
    // withhold the repaint of everything the compile pass now paints for it.
    let active_clip = match arena.get(id).escapes_ancestor_clips() {
        true => None,
        false => active_clip,
    };
    let visual_bounds = active_clip.map_or(full_bounds, |clip| clip.restrict(&full_bounds));
    let mut subtree_bounds = visual_bounds;
    let flow_bounds = visual_bounds;

    if let Some(settled) = prunable(arena, id, full_bounds, active_clip, ancestor_shifted) {
        #[cfg(debug_assertions)]
        assert_untouched(arena, id, parent_tx, context.clip);
        return settled;
    }

    let shifted = resolve_shift(arena, id, full_bounds, context, damage);

    let next_clip = if clip_axes.any() {
        let box_rect = ResolvedRect::builder()
            .x(node_abs.x)
            .y(node_abs.y)
            .width(painted.width)
            .height(painted.height)
            .build();
        Some(active_clip.map_or_else(
            || clip_axes.bound(&box_rect),
            |c| clip_axes.narrow(c, &box_rect),
        ))
    } else {
        active_clip
    };
    let next_viewport = if is_scroll_viewport {
        let box_rect = ResolvedRect::builder()
            .x(node_abs.x)
            .y(node_abs.y)
            .width(painted.width)
            .height(painted.height)
            .build();
        Some(box_rect)
    } else {
        scroll_viewport
    };

    let kids = arena.children(id);
    let child_count = kids.len();
    for i in 0..child_count {
        let child_subtree = resolve_spatial_and_damage(
            arena,
            kids[i],
            node_tx,
            SpatialContext {
                clip: next_clip,
                viewport: next_viewport,
                ancestor_shifted: ancestor_shifted || shifted,
                scale_factor,
            },
            damage,
            visited,
        );
        subtree_bounds = subtree_bounds.union(&child_subtree);
    }

    accumulate_own_damage(
        arena.get(id),
        &mut DamageAccum {
            full: full_bounds,
            flow: flow_bounds,
            clip: active_clip,
            shifted,
            ancestor_shifted,
            subtree: subtree_bounds,
            has_children: child_count > 0,
            damage,
        },
    );

    // Paint state, through the door that cannot touch a style: these four memos and the epoch that
    // certifies them are what the next frame's prune reads, and none of them is a shape fact.
    let state = arena.state_mut(id);
    state.paint.last_painted_bounds = Some(full_bounds);
    state.paint.last_painted_flow = Some(flow_bounds);
    state.paint.last_painted_clip = active_clip;
    state.paint.subtree_bounds = subtree_bounds;
    state.core.rect_epoch.commit();
    subtree_bounds
}

#[cfg(test)]
#[path = "damage_tests.rs"]
mod damage_tests;
#[cfg(test)]
#[path = "damage_prune_tests.rs"]
mod damage_prune_tests;
#[cfg(test)]
#[path = "damage_refresh_tests.rs"]
mod damage_refresh_tests;
