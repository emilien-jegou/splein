// Single responsibility: Node tree visual bounds evaluation, framing, and command emission.

use super::chunk_rule;
use super::counters::CompileCounters;
use super::emit::{emit_node_content, enter_node_frame, exit_node_frame, NodeLayer};
use super::imports::*;

fn note_unsettled_content(arena: &mut TreeArena, id: NodeId) {
    let unsettled = arena
        .get(id)
        .kind
        .primitive()
        .is_some_and(|primitive| !primitive.content_settled(&arena.get(id).state));
    if unsettled {
        arena.mark_unsettled_content();
    }
}

fn layer_decision(
    paint: &LayerPaint,
    node_has_layer: bool,
    has_children: bool,
    has_context_child: bool,
) -> (bool, bool, Option<LayerPaint>, MaskCut) {
    let has_overlay = paint.after_children.is_some();
    // A mask cuts what the node *produced*. A node that paints only its own surface produced that
    // surface, so it is cut in-pass and pays no target — which is the shape a canvas lives on. A
    // node with children produced a layer, so its mask has to cut the whole of it; anything less
    // leaves the children painting uncut, which is a mask that is silently half a mask.
    let masked_children = paint.mask.as_ref().is_some_and(|mask| !mask.is_empty()) && has_children;
    // `after_children` can stay in-pass only when every child is emitted
    // inline: a separate child chunk would paint after this overlay.
    let needs_layer = node_has_layer
        || paint.requires_isolation()
        || masked_children
        || (has_overlay && has_context_child);
    let mut enter_paint = paint.clone();
    enter_paint.after_children = None;
    let direct_paint = !needs_layer && !enter_paint.is_empty();
    let overlay = (has_overlay && !needs_layer).then(|| paint.clone());
    // A composite chain already means "the layer is what the paint produced", so a mask on one cuts
    // the content as it always has; a mask that opened the layer means the same thing.
    let composite_chain = paint.composite.as_ref().is_some_and(|chain| !chain.is_empty());
    let mask_cut = if masked_children || composite_chain {
        MaskCut::Content
    } else {
        MaskCut::Surface
    };
    (needs_layer, direct_paint, overlay, mask_cut)
}

/// Whether any child paints in a window of its own, which decides whether this node's overlay can
/// stay in-pass.
fn context_child(arena: &TreeArena, id: NodeId, isolates: bool) -> bool {
    arena.children(id).iter().any(|&child_id| {
        let child = arena.get(child_id);
        child.creates_stacking_context() || isolates || child.owns_paint_window()
    })
}

fn isolates_children(node: &LayoutNode) -> bool {
    node.style.isolate_children
}

/// The partition's boundary answer for `id`'s children, when it still describes them.
///
/// The emit loop and the stacking-context builder both ask "does this child open a chunk", and the
/// partition has already answered it for this frame's tree. Reading that answer is what keeps the
/// three walks one rule; asking `chunk_rule` again here threads a second `band` down a second
/// recursion, and a disagreement between them leaves a child compiled by neither (see
/// `SceneState::child_chunks`). A list of the wrong length describes a child list that has since
/// changed, so it is not an answer, and the caller falls back to the rule.
pub(crate) fn boundary_flags(
    arena: &TreeArena,
    id: NodeId,
    child_count: usize,
    live: &chunk_rule::ChunkBoundaries,
) -> smallvec::SmallVec<[bool; 8]> {
    let stamped = &arena.get(id).state.scene.child_chunks;
    if stamped.len() == child_count && child_count != 0 {
        return stamped.clone();
    }
    (0..child_count).map(|i| live.is_boundary(i)).collect()
}

/// Whether this subtree contributes nothing to the frame: it is off the viewport, or not drawn.
///
/// One rule with two reasons, because both mean the same thing downstream -- compile nothing, and
/// mark the chunk incomplete so a reveal replays content that never included it. A hidden node
/// keeps its slot (this walk never touches layout) and its state, because the node is still there.
fn skips_subtree(
    node: &LayoutNode,
    id: NodeId,
    paint_screen: ResolvedRect,
    viewport: ResolvedRect,
    is_stacking_root: bool,
) -> bool {
    if !node.contributes_paint() {
        return true;
    }
    let dirty = node.state.core.dirty;
    let subtree_settled = !dirty.contains(DirtyFlags::SUBTREE_DIRTY)
        && !dirty.contains(
            DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT | DirtyFlags::SCROLL,
        );
    if paint_screen.overlaps(&viewport)
        || node.style.has_layer
        || is_stacking_root
        || !subtree_settled
    {
        return false;
    }
    if frame_trace::enabled() {
        let key = node.key().map_or("-", |key| key.as_str());
        frame_trace::event(
            "compile.cull",
            format_args!(
                "node={} key={} visual={:?} viewport={:?} reason=offscreen-settled",
                id.packed(),
                key,
                paint_screen,
                viewport,
            ),
        );
    }
    true
}

/// Recursively traverses a node hierarchy and emits commands into the current scene chunk.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compile_node_hierarchy(
    arena: &mut TreeArena,
    id: NodeId,
    chunk: &mut SceneChunk,
    viewport: ResolvedRect,
    parent_tx: Transform,
    is_stacking_root: bool,
    resize_window: bool,
    density: f32,
    counters: &mut CompileCounters,
    band: bool,
) {
    let _component_compile_span =
        component_work_span(arena.get(id).component_owner.as_ref(), "scene_emit");
    let node = arena.get(id);
    // A stacking context root offsets its chunk from the inherited origin; flow nodes nest locally.
    // Every node is placed by its render box, so a node whose box is mid-flight lands
    // where it is being drawn rather than where layout eventually wants it.
    let painted = node.resolved_rect;
    // The paint bundle travels as one value; the isolation decision lives in
    // `LayerPaint::requires_isolation` plus the author's `has_layer`.
    let paint = node.style.paint.clone();
    let node_has_layer = node.style.has_layer;

    let own_tx = if is_stacking_root {
        parent_tx.multiply(&node.effective_transform())
    } else {
        // The node's own effective transform RIDEs here, not just in the
        // draw-time PushTransform: scroll offsets and pose translations
        // live in `effective_transform`, and the cull (visual_screen) plus
        // the abs chain below must see the SAME frame the renderer draws
        // with — otherwise culled-at-untransformed-position content is
        // permanently missing (the scroll row that stops after row N).
        parent_tx
            .multiply(&Transform::from_translation(painted.x, painted.y))
            .multiply(&node.effective_transform())
    };
    // Paint bounds, not the box: a node whose box is just off the viewport still paints its shadow
    // on screen, so culling on the box would cut every shadow at the viewport's edge.
    let paint_screen = node.compute_paint_bounds(&own_tx, None);
    // A culled node keeps its flags (the early return skips the clear at the
    // end of this function), so culling a dirty node lets its parent replay
    // content that never included it — and nothing re-emits it on reveal.
    // Only settled subtrees cull: a dirty offscreen node encodes (once,
    // cheap) and clears together with its parent, so reveal always replays
    // complete content.
    if skips_subtree(node, id, paint_screen, viewport, is_stacking_root) {
        chunk.content_complete = false;
        return;
    }

    let (off_x, off_y) = if is_stacking_root {
        let origin = parent_tx.transform_point(Point::ZERO);
        (origin.x, origin.y)
    } else {
        (painted.x, painted.y)
    };
    // offsets through the ancestor chain, so a transition moving an
    // ancestor reads as motion here. (Pure canvas-scroll shifts applied by
    // engines below compile are invisible to this — accepted: scroll keeps
    // subpixel placement.)
    // Absolute layout-space Y of the node's content origin: accumulated
    // offsets through the ancestor chain, so a transition moving an
    // ancestor reads as motion here. (Pure canvas-scroll shifts applied by
    // engines below compile are invisible to this — accepted: scroll keeps
    // subpixel placement.)
    let abs_origin = own_tx.transform_point(Point::ZERO);
    // The layer decision is two facts: an author-declared isolation
    // (`has_layer`), or a paint chain whose own semantics demand offscreen
    // sampling (backdrop readers, overlays, effects —
    // `LayerPaint::requires_isolation`). Presence alone no longer opens a
    // layer: a plain chain stamps as one `DrawSurface` op into the parent
    // pass, which for normal blends is pixel-equal to the layer round trip
    // at a fraction of the cost.
    let kids = arena.children(id);
    let isolates = isolates_children(node);
    let has_context_child = context_child(arena, id, isolates);
    let (needs_layer, direct_paint, overlay, mask_cut) =
        layer_decision(&paint, node_has_layer, !kids.is_empty(), has_context_child);
    if needs_layer {
        counters.layers_opened += 1;
    } else if direct_paint {
        counters.surface_draws += 1;
    }

    // Two boxes, two jobs: `rect` is the node's own box and resolves the
    // shape geometry (a stroke's annulus is centered on *this* boundary),
    // `extent` is that box grown by the paint outsets and covers everything
    // the stages actually touch. Splitting them keeps an outward band from
    // inflating the geometry or being cut by a quad or layer region.
    let rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(painted.width)
        .height(painted.height)
        .build();
    let layer = NodeLayer {
        needs_layer,
        direct_paint,
        overlay,
        rect,
        // The passes' geometry carries the surface's factor, so a `px` coverage band is measured in
        // device pixels and the box grown for it is the box it needs.
        extent: rect.outset(paint.outsets(&node.geo().with_density(density))),
        paint,
        mask_cut,
    };
    {
        let node_mut = arena.get_mut(id);
        // The subpixel settle observes the drawn box: a gliding box is *moving*,
        // so the settle follows it exactly (`dx`/`dy` stay zero) and resumes
        // snapping to the device grid once the glide lands.
        let drawn = node_mut.painted_rect();
        let paint = node_mut.rect_settle.observe(drawn);
        let dx = paint.x - drawn.x;
        let dy = paint.y - drawn.y;
        enter_node_frame(
            node_mut,
            chunk,
            off_x + dx,
            off_y + dy,
            LayerId::from_packed(id.packed()),
            is_stacking_root,
            &layer,
        );
        emit_node_content(node_mut, chunk, resize_window, abs_origin.y);
    }
    note_unsettled_content(arena, id);
    // Hoisted single copy: per-index `children()` calls rebuild the whole
    // child list N+1 times per node per frame.
    let child_count = kids.len();
    // Children that live in their own chunks — real stacking contexts, clip/absolute siblings (their
    // own paint window), isolated children of an `isolate_children` parent, and the content boundaries
    // `chunk_rule` proves sound — are compiled by the context loops, never inline here. Emitting both
    // would double-paint.
    //
    // Which children those are is the **partition's** answer, read from the stamp it left on the
    // parent (`SceneState::child_chunks`), not a second derivation here. Asking `chunk_rule` again
    // with this walk's `band` is the same question threaded down a different recursion, and the two
    // answers can disagree: a child the partition kept inline and this loop skipped was then compiled
    // by nobody, so its dirt never cleared and the damage walk failed the frame on a pruned ancestor
    // above it (`examples/draw`: closing the card, node 97 stamped to 95 and skipped as a boundary
    // here). One answer, read by every walk that emits, is what makes `chunk_rule` "the single
    // source" in fact rather than in its own doc header.
    let content_chunks = chunk_rule::content_chunk_children(arena, id, &kids, band);
    let boundaries = boundary_flags(arena, id, child_count, &content_chunks);
    for i in 0..child_count {
        let child_id = kids[i];
        let opens_chunk = boundaries[i];
        let child = arena.get(child_id);
        let creates_context = child.creates_stacking_context();
        let own_window = child.owns_paint_window();
        if !creates_context && !isolates && !own_window && !opens_chunk {
            compile_node_hierarchy(
                arena,
                child_id,
                chunk,
                viewport,
                own_tx,
                false,
                resize_window,
                density,
                counters,
                chunk_rule::band_into_inline(arena, band, child_id),
            );
        }
    }

    let node_mut = arena.get_mut(id);
    exit_node_frame(
        node_mut,
        chunk,
        LayerId::from_packed(id.packed()),
        is_stacking_root,
        &layer,
    );
    clear_compiled(node_mut);
}

/// Books a node as emitted: the four flags that say "this chunk's stream no longer describes it".
///
/// `INTERACTION` stays — it is a fact about input, not about pixels, and nothing in compile reads it.
/// Named rather than inlined because it is the emit pass's contract with the damage walk: what this
/// removes is what the next frame is allowed to prune on.
pub(crate) fn clear_compiled(node: &mut LayoutNode) {
    node.state.core.dirty.remove(
        DirtyFlags::PAINT
            | DirtyFlags::SCROLL
            | DirtyFlags::SUBTREE_DIRTY
            | DirtyFlags::CONTENT_DIRTY,
    );
}

/// Settles the "something under me changed" witness for a subtree whose chunk was replayed.
///
/// A mark lifts `SUBTREE_DIRTY` past chunk boundaries on purpose: the damage walk prunes from the
/// top, so an ancestor has to know that a descendant somewhere below it moved. Only a bake clears
/// the flag, and a chunk that replays is never baked — so a child chunk inherited the flag the
/// frame its subtree changed and then kept it for the rest of the session. Two consequences, both
/// paid every frame: its subtree could never prune, and the first mark that landed beside it left
/// the node `SUBTREE|INTERACTION` under an ancestor whose own flag had already been cleared by its
/// own bake, which is what the damage walk fails the frame on (`examples/draw`: a hover on a
/// control after a resize).
///
/// A replay *is* the emit — the chunk re-streams exactly what it baked, and anything that changed
/// inside it would have lifted `CONTENT_DIRTY` to this root and denied the replay — so the claim
/// settles here. The walk stops at a node that does not carry the flag (its own subtree is claimed
/// to be settled already, which is what the flag means) and at a nested chunk root, which answers
/// for itself the same way. Cost is the paths to the dirty nodes, not the subtree.
pub(crate) fn settle_replayed(arena: &mut TreeArena, root: NodeId) {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let node = arena.get_mut(id);
        if !node.state.core.dirty.contains(DirtyFlags::SUBTREE_DIRTY) {
            continue;
        }
        node.state.core.dirty.remove(DirtyFlags::SUBTREE_DIRTY);
        let children = arena.children(id).to_vec();
        for child in children {
            // A nested chunk root replayed or baked on its own gate, and settles its own subtree.
            if arena.chunk_owner(child) == Some(root) {
                stack.push(child);
            }
        }
    }
}

#[cfg(test)]
#[path = "layer_tests.rs"]
mod tests;
