// Responsibility: The retained stacking partition — which nodes are chunk roots, cached across frames
// and placed each frame.

use smallvec::SmallVec;

use super::imports::*;
use super::chunk_rule;
use super::retention::RetentionLog;
use super::stacking::{clips_imposed_by, StackFrame, StackWalk, StackingContext};

/// The tree's chunk-root partition, retained across frames.
///
/// `build_stacking_tree` walks every node to answer one structural question — which nodes open a
/// chunk of their own — and then derives origins, bounds and clips on the way back up. The first half
/// is a function of the tree's *shape* and of the few style fields the decision reads; the second half
/// is a function of this frame's rects and transforms. Measured 2026-12-14, the walk costs ~500–600 ns
/// per node in the debug profile whether or not it finds a context at all (10 000 plain rows: 5.99 ms),
/// so a frame that moved nothing still pays for the whole tree.
///
/// Here the two halves are separate. [`Partition::resolve`] answers the structural question once per
/// shape, recording for each chunk root the plain ancestors between it and its parent root — the only
/// nodes whose transform and clip have to be re-applied. [`Partition::place`] replays that list each
/// frame: O(roots × chain), not O(nodes).
///
/// The cache is keyed on a signature of exactly what the partition reads — tree shape, node identity,
/// and the style fields behind the decision. That is deliberate: a hand-maintained "the tree changed"
/// flag would be a new invariant to keep complete, and a missed bump is a wrong paint order rather
/// than a slow frame. A signature cannot be missed, only paid for, and it is a hash per node against a
/// walk per node.
#[derive(Default)]
pub(crate) struct Partition {
    /// The shape signature this partition was built from, kept so a debug build can still prove the
    /// epoch right. Release builds never read it, and never pay to compute it.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    signature: Option<u64>,
    /// The shape epoch this partition was built against: the tree's own count of structural and
    /// shape-bearing style changes, so a frame that changed nothing rebuilds nothing.
    epoch: Option<u64>,
    roots: Vec<Root>,
    /// Which roots this frame's viewport can see, filled by [`Partition::cull`]. Empty means nobody
    /// asked, and every root is placed.
    visible: Vec<bool>,
    /// The arrays one placement fills, kept with the partition.
    ///
    /// Placement is O(roots) and used to allocate six arrays per frame — one of them sized by every
    /// root in the tree, filled before it is written. The partition outlives the frame; the shape of
    /// its output does not change between frames of a page, so neither do the buffers. Nothing here is
    /// state: each array is cleared before it is filled, so a frame cannot read what the last one left.
    scratch: PlaceScratch,
}

/// The buffers [`Partition::place`] fills, in the order it fills them.
#[derive(Default)]
struct PlaceScratch {
    /// Root slot to its place among the placed roots, or `u32::MAX` where it was culled.
    position: Vec<u32>,
    /// Placed-root children, by placed index.
    children: Vec<SmallVec<[usize; 4]>>,
    /// Whether each placed root paints below its siblings, on the same index as `children`.
    below: Vec<bool>,
    /// The placed roots that have no root parent, in placement order.
    top: SmallVec<[usize; 8]>,
    /// What each placed root hands its children: its own transform and the clips it imposes.
    state: Vec<(Transform, InheritedClips)>,
    /// Each placed root's context, before `assemble` links the tree together.
    built: Vec<Option<Box<StackingContext>>>,
}

/// One chunk root, as the structure sees it.
struct Root {
    node: NodeId,
    z: i32,
    /// The root that owns this one, by index into [`Partition::roots`].
    parent: Option<usize>,
    /// Whether this root paints below its siblings (`PaintLayer::Below`).
    below: bool,
    /// The plain nodes between the parent root and this one, outermost first. Each contributes a
    /// translation, its effective transform and, if it clips, an inherited clip.
    chain: SmallVec<[NodeId; 4]>,
}

impl Partition {
    /// Brings the partition up to date with `arena` and returns it.
    ///
    /// The question is "did the shape move", and the arena answers it from an epoch folded out of its
    /// own mutation doors — one comparison per *written* node, rather than a hash over every node in
    /// the tree. What keeps the epoch honest is the doors themselves (`tree/shape_watch.rs`), and
    /// what keeps *them* honest is the cross-check below: in a debug build the conservative signature
    /// is still computed and compared against the one the epoch let us skip.
    /// The shape epoch this partition last built against, and how many roots it holds.
    ///
    /// Read by the frame trace: a `resolve` that costs a whole-tree pass every frame is either an
    /// epoch that keeps moving or a `collect` that keeps running, and those are different bugs.
    pub(crate) fn epoch(&self) -> (Option<u64>, usize) {
        (self.epoch, self.roots.len())
    }

    pub(crate) fn resolve(&mut self, arena: &mut TreeArena, root: NodeId) {
        let epoch = arena.shape_epoch();
        if self.epoch == Some(epoch) {
            #[cfg(debug_assertions)]
            debug_assert_eq!(
                self.signature,
                Some(crate::tree::shape_watch::shape_signature(arena, root)),
                "the shape epoch did not move for a change the partition depends on — a mutation \
                 door is missing from `tree/shape_watch.rs`"
            );
            return;
        }
        self.roots.clear();
        // The compile root owns the top chunk: it is a stacking context, and the walk below only ever
        // decides about its *children*.
        arena.state_mut(root).scene.chunk_owner = Some(root);
        collect(
            arena,
            root,
            None,
            root,
            &mut SmallVec::new(),
            &mut self.roots,
            false,
        );
        // Every node's owner was just written against this epoch, which is what makes a mark's
        // question ("which chunk will emit me?") answerable in O(1) until the shape moves again.
        arena.stamp_chunk_owners(epoch);
        // Debug only: nothing in a release build reads it, and it is a hash over every node in the
        // tree — so computing it there charged a full-tree pass to every frame whose shape moved.
        #[cfg(debug_assertions)]
        {
            self.signature = Some(crate::tree::shape_watch::shape_signature(arena, root));
        }
        self.epoch = Some(epoch);
    }

    /// Marks the roots the viewport can see, and drops the retained chunk of any root it cannot
    /// that has changed since that chunk was baked.
    ///
    /// A hidden root is not placed, so nothing below it is compiled: the frame pays one bounds test
    /// per root instead of a bake per node, and a page of 8 000 rows costs its visible rows rather
    /// than all of them. This is not a new predicate. `resolve_replay` already filters a retained
    /// chunk by `subtree_bounds ∩ viewport` and `compile_fresh_chunk` already declines to push a
    /// chunk outside it, so a hidden root contributes nothing to the frame either way; the rule,
    /// stated once, is that a root the viewport cannot see is not worth placing.
    ///
    /// Visibility is monotone down the tree — a child's subtree bounds are inside its parent's — so
    /// hiding a root hides the roots below it, and the parent test is what keeps the context tree
    /// from orphaning a child whose parent was skipped.
    ///
    /// The release is half of the correctness argument. A culled node keeps whatever chunk it was
    /// last baked with, `SUBTREE_DIRTY` is cleared by the frames in between, and the frame that
    /// brings it back would replay a chunk from before the change — so a changed node's chunk goes
    /// as it is culled, and the frame that can see it pays one cold bake.
    ///
    /// Returns how many roots the viewport hid.
    pub(crate) fn cull(
        &mut self,
        arena: &mut TreeArena,
        viewport: ResolvedRect,
        retention: &mut RetentionLog,
    ) -> usize {
        self.visible.clear();
        let mut hidden = 0;
        for slot in 0..self.roots.len() {
            let node = self.roots[slot].node;
            let parent_seen = self.roots[slot]
                .parent
                .is_none_or(|parent| self.visible[parent]);
            let seen =
                parent_seen && arena.get(node).state.paint.subtree_bounds.overlaps(&viewport);
            if !seen {
                hidden += 1;
                if !arena.get(node).state.core.dirty.is_empty() {
                    retention.release(arena, node);
                }
            }
            self.visible.push(seen);
        }
        hidden
    }

    /// Whether this frame's cull left `slot` standing.
    #[inline(always)]
    fn seen(&self, slot: usize) -> bool {
        self.visible.get(slot).copied().unwrap_or(true)
    }

    /// Places the partition for one frame: origins, bounds and inherited clips.
    ///
    /// The only half that runs when the shape did not change. A root's transform and clips come from
    /// its parent root plus the plain chain between them — never from a walk over the whole tree — so
    /// the frame pays for the roots, not for the nodes that surround them.
    pub(crate) fn place(
        &mut self,
        arena: &TreeArena,
        root_ctx: &mut StackingContext,
        frame: StackFrame<'_>,
        walk: &mut StackWalk<'_>,
    ) {
        let StackFrame {
            parent_tx: root_tx,
            inherited: root_clips,
        } = frame;
        if self.roots.is_empty() {
            return;
        }
        // Borrowed apart: the structure is read, the buffers are written, and the two are fields of the
        // same retained value. Nothing below calls a method on `self`, which is what would make the
        // split illegal — and keeping it a split is the point, since the buffers outlive the frame.
        let Partition {
            roots,
            visible,
            scratch,
            ..
        } = self;
        let seen = |slot: usize| visible.get(slot).copied().unwrap_or(true);
        let PlaceScratch {
            position,
            children,
            below,
            top,
            state,
            built,
        } = scratch;
        position.clear();
        children.clear();
        below.clear();
        top.clear();
        state.clear();
        built.clear();

        // The per-root arrays are sized by the roots this frame *places*, not by the roots the tree
        // has. They used to carry a placeholder per culled root so that a root's index was its slot —
        // which at 8 000 rows meant writing 800 KB of zeroes a frame to place 40 roots. `position`
        // maps a slot to its place among the placed ones, and costs one u32 per root.
        position.resize(roots.len(), u32::MAX);
        for (slot, root) in roots.iter().enumerate() {
            if !seen(slot) {
                continue;
            }
            position[slot] = children.len() as u32;
            children.push(SmallVec::new());
            below.push(root.below);
            match root.parent {
                Some(parent) => children[position[parent] as usize].push(position[slot] as usize),
                None => top.push(position[slot] as usize),
            }
        }
        state.reserve(children.len());
        built.reserve(children.len());

        // Per-placed-root state in pre-order: `roots` is stored pre-order, so a parent's entry is
        // always complete before a child asks for it — a placed root's parent is placed too, because
        // the cull never hides a child while showing its parent.
        for (slot, root) in roots.iter().enumerate() {
            if !seen(slot) {
                continue;
            }
            let (mut tx, mut clips) = match root.parent {
                Some(parent) => state[position[parent] as usize].clone(),
                None => (root_tx, root_clips.clone()),
            };
            for ancestor in &root.chain {
                let node = arena.get(*ancestor);
                tx = tx.multiply(&place_of(node));
                tx = tx.multiply(&node.effective_transform());
                clips.extend(clips_imposed_by(node, tx.transform_point(Point::ZERO)));
            }
            let node = arena.get(root.node);
            // A box placed on the window is outside the page's clips — the same rule the recursive
            // walk applies when it hands a child its frame, and the reason `fixed` exists.
            if node.escapes_ancestor_clips() {
                clips = InheritedClips::new();
            }
            let child_tx = tx.multiply(&place_of(node));
            let abs_origin = child_tx.transform_point(Point::ZERO);
            walk.bounds.push(
                ResolvedRect::builder()
                    .x(abs_origin.x)
                    .y(abs_origin.y)
                    .width(node.resolved_rect.width)
                    .height(node.resolved_rect.height)
                    .build(),
            );
            *walk.count += 1;
            // Boxed as it is built, not after: `assemble` below moves contexts between parents, and a
            // context is over a hundred bytes. A box moves eight.
            let mut ctx = Box::new(StackingContext::new(root.node, root.z, abs_origin));
            ctx.inherited_clips = clips.clone();
            built.push(Some(ctx));

            let self_tx = child_tx.multiply(&node.effective_transform());
            let mut self_clips = clips;
            self_clips.extend(clips_imposed_by(node, self_tx.transform_point(Point::ZERO)));
            state.push((self_tx, self_clips));
        }

        for &slot in top.iter() {
            if let Some(ctx) = assemble(slot, children, below, built) {
                match below[slot] {
                    true => root_ctx.negative_z.push(ctx),
                    false => root_ctx.positive_z.push(ctx),
                }
            }
        }
        // The tree's own context sorts last, exactly as the recursive walk does it after its top-level
        // children: stable, equal z by tree order, and the pushes above are in pre-order.
        root_ctx.negative_z.sort_by_key(|ctx| ctx.z_index);
        root_ctx.positive_z.sort_by_key(|ctx| ctx.z_index);
    }
}

/// Walks the tree once and records every chunk root with the plain chain that leads to it.
///
/// `band` is the paint-over-children flag the content-chunk rule reads: whether an ancestor *within
/// this chunk* paints a stage over the subtree, which forbids a boundary beneath it. A fake descent
/// into a root of its own starts the flag over — that root's chunk is emitted after its parent's, so a
/// band in the parent cannot sit above anything inside it.
///
/// `owner` is the chunk root whose stream the children being walked are emitted into, and each child
/// is stamped with the answer for itself: itself where it opens a chunk, and the enclosing root where
/// it stays inline. That stamp is the whole of what `tree/invalidation.rs` reads to decide which chunk
/// a change has to reach, so it is written here — the one walk that already knows.
#[allow(clippy::too_many_arguments)]
fn collect(
    arena: &mut TreeArena,
    parent: NodeId,
    parent_root: Option<usize>,
    owner: NodeId,
    chain: &mut SmallVec<[NodeId; 4]>,
    out: &mut Vec<Root>,
    band: bool,
) {
    let isolate = arena.get(parent).style.isolate_children;
    let children: SmallVec<[NodeId; 8]> = arena.each_child(parent).collect();
    let content_chunks = chunk_rule::content_chunk_children(arena, parent, &children, band);
    // Stamped for the two walks that emit: one answer, decided once (see `SceneState::child_chunks`).
    let mut stamped = smallvec::SmallVec::new();
    for index in 0..children.len() {
        stamped.push(content_chunks.is_boundary(index));
    }
    arena.state_mut(parent).scene.child_chunks = stamped;
    for (index, &child) in children.iter().enumerate() {
        let opens_chunk = {
            let node = arena.get(child);
            node.creates_stacking_context()
                || isolate
                || node.owns_paint_window()
                || content_chunks.is_boundary(index)
        };
        if opens_chunk {
            let layer = arena.get(child).paint_layer();
            let slot = out.len();
            out.push(Root {
                node: child,
                z: layer.z(),
                parent: parent_root,
                below: matches!(layer, PaintLayer::Below(_)),
                chain: chain.clone(),
            });
            arena.state_mut(child).scene.chunk_owner = Some(child);
            let child_band = chunk_rule::band_into_root(arena, child);
            collect(
                arena,
                child,
                Some(slot),
                child,
                &mut SmallVec::new(),
                out,
                child_band,
            );
        } else {
            arena.state_mut(child).scene.chunk_owner = Some(owner);
            chain.push(child);
            let child_band = chunk_rule::band_into_inline(arena, band, child);
            collect(
                arena,
                child,
                parent_root,
                owner,
                chain,
                out,
                child_band,
            );
            chain.pop();
        }
    }
}

/// Rebuilds one root's subtree, children first in paint order.
fn assemble(
    slot: usize,
    children: &[SmallVec<[usize; 4]>],
    below: &[bool],
    built: &mut [Option<Box<StackingContext>>],
) -> Option<Box<StackingContext>> {
    let mut ctx = built[slot].take()?;
    for &child in &children[slot] {
        if let Some(child_ctx) = assemble(child, children, below, built) {
            match below[child] {
                true => ctx.negative_z.push(child_ctx),
                false => ctx.positive_z.push(child_ctx),
            }
        }
    }
    // Stable, exactly as the recursive walk does after its own children: equal z resolves by tree
    // order, and the pushes above are in pre-order.
    ctx.negative_z.sort_by_key(|ctx| ctx.z_index);
    ctx.positive_z.sort_by_key(|ctx| ctx.z_index);
    Some(ctx)
}

/// The translation a node's box contributes before its own transform.
fn place_of(node: &LayoutNode) -> Transform {
    Transform::from_translation(node.resolved_rect.x, node.resolved_rect.y)
}

#[cfg(test)]
#[path = "partition_tests.rs"]
mod tests;
