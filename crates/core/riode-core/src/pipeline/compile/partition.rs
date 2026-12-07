// Responsibility: The retained stacking partition — which nodes are chunk roots, cached across frames
// and placed each frame.

use std::hash::{Hash, Hasher};

use smallvec::SmallVec;

use super::imports::*;
use super::stacking::{clips_imposed_by, StackFrame, StackingContext, StackWalk};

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
    signature: Option<u64>,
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
    pub(crate) fn resolve(&mut self, arena: &TreeArena, root: NodeId) {
        let signature = shape_signature(arena, root);
        if self.signature != Some(signature) {
            self.roots.clear();
            collect(arena, root, None, &mut SmallVec::new(), &mut self.roots);
            self.signature = Some(signature);
        }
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
            walk.bounds.push(ResolvedRect::new(
                abs_origin.x,
                abs_origin.y,
                node.resolved_rect.width,
                node.resolved_rect.height,
            ));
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
fn collect(
    arena: &TreeArena,
    parent: NodeId,
    parent_root: Option<usize>,
    chain: &mut SmallVec<[NodeId; 4]>,
    out: &mut Vec<Root>,
) {
    let isolate = arena.get(parent).style.isolate_children;
    for child in arena.each_child(parent) {
        let node = arena.get(child);
        let own_window = node.owns_paint_window();
        if node.creates_stacking_context() || isolate || own_window {
            let layer = node.paint_layer();
            let slot = out.len();
            out.push(Root {
                node: child,
                z: layer.z(),
                parent: parent_root,
                below: matches!(layer, PaintLayer::Below(_)),
                chain: chain.clone(),
            });
            collect(arena, child, Some(slot), &mut SmallVec::new(), out);
        } else {
            chain.push(child);
            collect(arena, child, parent_root, chain, out);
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

/// What the partition is a function of: the shape of the tree, and the style fields the chunk-root
/// decision and the paint layer read. Rects and transforms are absent on purpose — those are
/// [`Partition::place`]'s work, not the structure's.
fn shape_signature(arena: &TreeArena, root: NodeId) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    root.packed().hash(&mut hasher);
    hash_shape(arena, root, &mut hasher);
    hasher.finish()
}

fn hash_shape(arena: &TreeArena, parent: NodeId, hasher: &mut rustc_hash::FxHasher) {
    let mut children = 0u32;
    for child in arena.each_child(parent) {
        children += 1;
        let style = &arena.get(child).style;
        // Two words per node: its identity, then the four bits and the level that decide whether it
        // opens a chunk and which layer it lands in. The trailing child count per parent is what
        // makes nesting part of the signature without a depth counter.
        hasher.write_u64(child.packed());
        let mut facts = u64::from(style.z_index.level().cast_unsigned());
        facts |= u64::from(style.is_overlay) << 32;
        facts |= u64::from(style.isolate_children) << 33;
        facts |= u64::from(style.clip.any()) << 34;
        facts |= u64::from(style.position.is_absolute()) << 35;
        hasher.write_u64(facts);
        hash_shape(arena, child, hasher);
    }
    hasher.write_u32(children);
}

#[cfg(test)]
#[path = "partition_tests.rs"]
mod tests;
