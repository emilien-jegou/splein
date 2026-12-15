// Responsibility: The retained stacking partition — which nodes are chunk roots, cached across frames
// and placed each frame.

use smallvec::SmallVec;

use super::imports::*;
use super::chunk_rule;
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
    /// epoch right. Release builds never read it.
    signature: Option<u64>,
    /// The shape epoch this partition was built against: the tree's own count of structural and
    /// shape-bearing style changes, so a frame that changed nothing rebuilds nothing.
    epoch: Option<u64>,
    roots: Vec<Root>,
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
        collect(
            arena,
            root,
            None,
            &mut SmallVec::new(),
            &mut self.roots,
            false,
        );
        self.signature = Some(crate::tree::shape_watch::shape_signature(arena, root));
        self.epoch = Some(epoch);
    }

    /// Places the partition for one frame: origins, bounds and inherited clips.
    ///
    /// The only half that runs when the shape did not change. A root's transform and clips come from
    /// its parent root plus the plain chain between them — never from a walk over the whole tree — so
    /// the frame pays for the roots, not for the nodes that surround them.
    pub(crate) fn place(
        &self,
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
        let mut children: Vec<SmallVec<[usize; 4]>> = vec![SmallVec::new(); self.roots.len()];
        let mut top: SmallVec<[usize; 8]> = SmallVec::new();
        for (slot, root) in self.roots.iter().enumerate() {
            match root.parent {
                Some(parent) => children[parent].push(slot),
                None => top.push(slot),
            }
        }

        // Per-root state in pre-order: `roots` is stored pre-order, so a parent's entry is always
        // complete before a child asks for it.
        let mut state: Vec<(Transform, InheritedClips)> = Vec::with_capacity(self.roots.len());
        let mut built: Vec<Option<StackingContext>> = Vec::with_capacity(self.roots.len());
        for root in &self.roots {
            let (mut tx, mut clips) = match root.parent {
                Some(parent) => state[parent].clone(),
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
            let mut ctx = StackingContext::new(root.node, root.z, abs_origin);
            ctx.inherited_clips = clips.clone();
            built.push(Some(ctx));

            let self_tx = child_tx.multiply(&node.effective_transform());
            let mut self_clips = clips;
            self_clips.extend(clips_imposed_by(node, self_tx.transform_point(Point::ZERO)));
            state.push((self_tx, self_clips));
        }

        let below: Vec<bool> = self.roots.iter().map(|root| root.below).collect();
        for slot in top {
            if let Some(ctx) = assemble(slot, &children, &below, &mut built) {
                match below[slot] {
                    true => root_ctx.negative_z.push(Box::new(ctx)),
                    false => root_ctx.positive_z.push(Box::new(ctx)),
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
fn collect(
    arena: &TreeArena,
    parent: NodeId,
    parent_root: Option<usize>,
    chain: &mut SmallVec<[NodeId; 4]>,
    out: &mut Vec<Root>,
    band: bool,
) {
    let isolate = arena.get(parent).style.isolate_children;
    let children: SmallVec<[NodeId; 8]> = arena.each_child(parent).collect();
    let content_chunks = chunk_rule::content_chunk_children(arena, parent, &children, band);
    for &child in &children {
        let node = arena.get(child);
        let own_window = node.owns_paint_window();
        if node.creates_stacking_context() || isolate || own_window || content_chunks.contains(&child)
        {
            let layer = node.paint_layer();
            let slot = out.len();
            out.push(Root {
                node: child,
                z: layer.z(),
                parent: parent_root,
                below: matches!(layer, PaintLayer::Below(_)),
                chain: chain.clone(),
            });
            collect(
                arena,
                child,
                Some(slot),
                &mut SmallVec::new(),
                out,
                chunk_rule::band_into_root(arena, child),
            );
        } else {
            chain.push(child);
            collect(
                arena,
                child,
                parent_root,
                chain,
                out,
                chunk_rule::band_into_inline(arena, band, child),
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
    built: &mut Vec<Option<StackingContext>>,
) -> Option<StackingContext> {
    let mut ctx = built[slot].take()?;
    for &child in &children[slot] {
        if let Some(child_ctx) = assemble(child, children, below, built) {
            match below[child] {
                true => ctx.negative_z.push(Box::new(child_ctx)),
                false => ctx.positive_z.push(Box::new(child_ctx)),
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
