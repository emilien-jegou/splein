// Single responsibility: Stacking context tree construction and z-index order partitioning.

use smallvec::SmallVec;

use super::imports::*;

/// Hierarchical stacking context partitioning nodes by z-index and overlay status.
pub(crate) struct StackingContext {
    pub(crate) node_id: NodeId,
    pub(crate) z_index: i32,
    pub(crate) abs_origin: Point,
    /// Ancestor clips to re-assert at the top of this context's chunk.
    pub(crate) inherited_clips: InheritedClips,
    /// Boxed: z-children are rare (most contexts have 0-2), so inline
    /// SmallVec storage avoids a heap trip per list per frame (N6).
    pub(crate) negative_z: SmallVec<[Box<StackingContext>; 2]>,
    pub(crate) positive_z: SmallVec<[Box<StackingContext>; 2]>,
}

impl StackingContext {
    #[inline(always)]
    pub(crate) fn new(node_id: NodeId, z_index: i32, abs_origin: Point) -> Self {
        Self {
            node_id,
            z_index,
            abs_origin,
            inherited_clips: InheritedClips::new(),
            negative_z: SmallVec::new(),
            positive_z: SmallVec::new(),
        }
    }
}

/// The clips a node imposes on its descendants, in absolute screen space.
///
/// Mirrors `enter_node_frame` exactly: a clipping node bounds its content with
/// its render box, square. A descendant chunk therefore has to push whatever
/// its parent pushed, or it paints outside a shrinking parent.
pub(super) fn clips_imposed_by(node: &LayoutNode, abs_origin: Point) -> InheritedClips {
    let mut clips = InheritedClips::new();
    if node.style.clip.any() {
        let painted = node.resolved_rect;
        clips.push(InheritedClip {
            rect: ResolvedRect::builder()
                .x(abs_origin.x)
                .y(abs_origin.y)
                .width(painted.width)
                .height(painted.height)
                .build(),
        });
    }
    clips
}

/// The transform and clips a subtree inherits from its parent — what the walk threads down and what
/// `Partition::place` replays from the retained chain.
#[derive(Clone, Copy)]
pub(crate) struct StackFrame<'a> {
    pub(crate) parent_tx: Transform,
    pub(crate) inherited: &'a InheritedClips,
}

pub(crate) struct StackWalk<'a> {
    pub(crate) count: &'a mut usize,
    pub(crate) bounds: &'a mut Vec<ResolvedRect>,
}

/// Recursively builds the stacking context tree and sorts negative/positive contexts.
///
/// The reference implementation: `partition` answers the same question by caching the structural half
/// and is held to this walk by `partition::tests::the_retained_partition_matches_the_walk`, which is
/// why this stays in the tree rather than being deleted with its last caller.
#[cfg(test)]
pub(crate) fn build_stacking_tree(
    arena: &TreeArena,
    parent_id: NodeId,
    current_ctx: &mut StackingContext,
    frame: StackFrame<'_>,
    walk: &mut StackWalk<'_>,
    band: bool,
) {
    let StackFrame {
        parent_tx,
        inherited,
    } = frame;
    // This node's own clip applies to every descendant chunk spawned below it.
    let mut child_inherited = inherited.clone();
    {
        let node = arena.get(parent_id);
        let abs_origin = parent_tx.transform_point(Point::ZERO);
        child_inherited.extend(clips_imposed_by(node, abs_origin));
    }

    // An isolating parent compiles every child as its own chunk, so clean
    // siblings replay while one changes. Paint order is unchanged: same z,
    // stable sort below. (compile_node_hierarchy skips these children for
    // the same reason it skips real stacking contexts.)
    let isolate = arena.get(parent_id).style.isolate_children;
    let kids: smallvec::SmallVec<[NodeId; 8]> = arena.each_child(parent_id).collect();
    let content_chunks = super::chunk_rule::content_chunk_children(arena, parent_id, &kids, band);
    let boundaries =
        super::hierarchy::boundary_flags(arena, parent_id, kids.len(), &content_chunks);
    for (index, &child_id) in kids.iter().enumerate() {
        let child = arena.get(child_id);
        let painted = child.resolved_rect;
        let child_tx = parent_tx.multiply(&Transform::from_translation(painted.x, painted.y));

        // Chunk-root candidates beyond z/overlay: a child that clips, hangs
        // absolute, or sits under an isolating parent paints in a *window of
        // its own*; compiling it into the enclosing chunk would interleave
        // its pixels with whatever else that chunk holds — a later-sibling
        // scrollbar thumb compiled inline into the root chunk painted UNDER
        // the row chunks the isolating content group had already spawned
        // (the thumb-behind-rows regression). A subtree root per sibling
        // keeps painter's order exactly: tree order, stable sort below.
        let own_window = child.owns_paint_window();
        if child.creates_stacking_context() || isolate || own_window || boundaries[index] {
            *walk.count += 1;
            // The chunk origin is the child's rendered box origin, before its own transform.
            let child_origin = child_tx.transform_point(Point::ZERO);
            let abs_rect = ResolvedRect::builder()
                .x(child_origin.x)
                .y(child_origin.y)
                .width(painted.width)
                .height(painted.height)
                .build();
            walk.bounds.push(abs_rect);

            let effective_z = child.paint_layer().z();
            let mut child_ctx = StackingContext::new(child_id, effective_z, child_origin);
            // A box placed on the window is outside the page's clips, so what it inherits starts
            // empty here rather than being narrowed on the way down.
            let child_clips = if child.escapes_ancestor_clips() {
                InheritedClips::new()
            } else {
                child_inherited.clone()
            };
            child_ctx.inherited_clips = child_clips.clone();
            build_stacking_tree(
                arena,
                child_id,
                &mut child_ctx,
                StackFrame {
                    parent_tx: child_tx.multiply(&child.effective_transform()),
                    inherited: &child_clips,
                },
                walk,
                super::chunk_rule::band_into_root(arena, child_id),
            );

            if child.paint_layer() == PaintLayer::Below(effective_z) {
                current_ctx.negative_z.push(Box::new(child_ctx));
            } else {
                current_ctx.positive_z.push(Box::new(child_ctx));
            }
        } else {
            // The child's own effective transform rides WITH the flow
            // descent: scroll offsets and pose translations live there, and
            // every chunk spawned below (isolated rows are context children
            // of the transformed carrier) derives its origin and cull frame
            // from this chain. Without it, scrolled content culls and
            // rebases at untransformed positions.
            build_stacking_tree(
                arena,
                child_id,
                current_ctx,
                StackFrame {
                    parent_tx: child_tx.multiply(&child.effective_transform()),
                    inherited: &child_inherited,
                },
                walk,
                super::chunk_rule::band_into_inline(arena, band, child_id),
            );
        }
    }

    // Stable: equal z-index resolves by tree order (later sibling paints above),
    // and only a stable sort preserves the insertion order the walk produced.
    current_ctx.negative_z.sort_by_key(|ctx| ctx.z_index);
    current_ctx.positive_z.sort_by_key(|ctx| ctx.z_index);
}
