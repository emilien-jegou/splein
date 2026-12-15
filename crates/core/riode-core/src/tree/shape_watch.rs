// Responsibility: The epoch that says whether the tree's *shape* moved, so the partition rebuilds only when it did.
//
// The partition is a function of two things: the tree's structure, and seven style facts per node
// (their paint level, whether they are an overlay, whether they isolate their children, whether they
// clip, whether they are absolutely placed, whether their size reads their content, and whether they
// paint a stage over their children). It used to re-prove that by hashing every node of the
// tree, every frame — O(total structure) work on frames where nothing had changed, which is what
// "incremental" is not.
//
// An epoch owned by the mutation doors is the obvious cure and the obvious trap: a door that is
// missed leaves a stale partition, and a stale partition is wrong pixels, not slow pixels. So the
// watch does not ask writers to declare anything. It records the shape facts of a node *as they were
// before the write* (`note_touch`, called by the doors that hand out `&mut LayoutNode`) and, at the
// next query, compares the facts it now sees against what it recorded. A node nobody wrote through a
// door cannot have changed, because there is no other way to reach it: `get_mut`, `edit_style` and
// `edit_runs` are the tree's only mutable doors, and the four structural operations bump the epoch
// directly.
//
// Two consequences worth stating. The cost after the first frame is one comparison per *written*
// node, so a frame that touches nothing pays nothing and a frame that touches ten nodes pays ten
// comparisons — the property the audit asked for, without trusting any writer to remember. And the
// first query after construction always rebuilds, so a partition can never start out stale.

use rustc_hash::{FxHashMap, FxHasher};
use std::hash::{Hash, Hasher};

use super::{LayoutNode, NodeId};

/// The style facts that decide whether a node opens a chunk and which layer it lands in.
///
/// This is the whole of what the partition reads from a style, as one word. It is the same value the
/// hash signature packs, so the watch and the signature cannot drift into measuring different things —
/// and the debug-build cross-check in `Partition::resolve` is what proves they still agree.
pub(crate) fn shape_facts(node: &LayoutNode) -> u64 {
    let style = &node.style;
    let mut facts = u64::from(style.z_index.level().cast_unsigned());
    facts |= u64::from(style.is_overlay) << 32;
    facts |= u64::from(style.isolate_children) << 33;
    facts |= u64::from(style.clip.any()) << 34;
    facts |= u64::from(style.position.is_absolute()) << 35;
    // The content-chunk boundary (`compile::chunk_rule`) reads two more. A box whose size does not read
    // its content may own a retained chunk of its own, and one that paints over its children may not
    // have a boundary beneath it while that band stays in-pass. A boundary that flipped without the
    // epoch moving is a stale partition — wrong pixels, not slow pixels — so they are watched for the
    // same reason the five above are.
    facts |= u64::from(!node.bounds_content()) << 36;
    facts |= u64::from(node.paints_over_children()) << 37;
    facts
}

/// The full shape signature: structure and style facts, as the partition's cache key used to be.
///
/// Kept for the debug cross-check (and for tests): an epoch is only as good as its doors, and the
/// honest way to keep them covered is to still be able to compute the conservative answer.
pub(crate) fn shape_signature(arena: &super::TreeArena, root: NodeId) -> u64 {
    let mut hasher = FxHasher::default();
    root.packed().hash(&mut hasher);
    hash_shape(arena, root, &mut hasher);
    hasher.finish()
}

fn hash_shape(arena: &super::TreeArena, parent: NodeId, hasher: &mut FxHasher) {
    let mut children = 0u32;
    for child in arena.each_child(parent) {
        children += 1;
        hasher.write_u64(child.packed());
        hasher.write_u64(shape_facts(arena.get(child)));
        hash_shape(arena, child, hasher);
    }
    hasher.write_u32(children);
}

/// What the doors have told the watch since the last query.
#[derive(Default)]
pub(crate) struct ShapeWatch {
    /// Nodes written since the last query, with the facts they had when the write was handed out.
    touched: FxHashMap<NodeId, u64>,
    /// A node was inserted, removed or reparented: the structure itself moved.
    structural: bool,
    /// How many times the watch has reported a move. The partition caches against this number.
    epoch: u64,
    /// How many nodes the doors handed out since the last query.
    ///
    /// Kept because the epoch's own cost is proportional to it and nothing else: a `resolve` that
    /// takes 0.25 ms on a frame whose shape did not move is 8 000 writes that could not have moved it,
    /// and the number is the only way to see which walk is doing the writing.
    ///
    /// Counted here rather than read off `touched` at query time, because the epoch is now folded by
    /// whoever needs a trusted answer — a mark, mid-frame — so the set is already drained by the time
    /// the partition asks. The count is what the partition's trace reports, so it has to survive those
    /// folds and is only cleared by the partition's own query.
    touched_since_query: usize,
    /// Whether any query has happened: the first one always moves, so no cache starts out fresh.
    queried: bool,
}

impl ShapeWatch {
    /// Records a node's shape facts *before* a mutable door hands out its node.
    ///
    /// First write wins, and that is what makes the comparison mean "the shape this frame ended with,
    /// against the shape the partition was built from". Several writes to one node in one frame keep
    /// the facts it had before the first of them, so a fact set and unset inside the frame agrees with
    /// the baseline again — correctly, because the partition it was built from is still right.
    pub(crate) fn note_touch(&mut self, id: NodeId, node: &LayoutNode) {
        self.touched_since_query += 1;
        self.touched.entry(id).or_insert_with(|| shape_facts(node));
    }

    /// Records that the structure moved: a slot was filled, freed or relinked.
    pub(crate) fn note_structural(&mut self) {
        self.structural = true;
    }

    /// The current epoch, after folding in everything the doors reported since the last call.
    pub(crate) fn epoch(&mut self, arena: &super::TreeArena) -> u64 {
        let mut moved = !self.queried || self.structural;
        self.queried = true;
        if !moved {
            for (id, before) in self.touched.drain() {
                // A freed slot is a structural change by definition; a live one moved only if the
                // facts it now reports differ from the ones recorded when the write was handed out.
                if !arena.is_valid(id) || shape_facts(arena.get(id)) != before {
                    moved = true;
                    break;
                }
            }
        }
        self.touched.clear();
        self.structural = false;
        if moved {
            self.epoch = self.epoch.wrapping_add(1).max(1);
        }
        self.epoch
    }

    /// How many nodes the doors handed out since the last query, and clears the tally.
    pub(crate) fn take_query_tally(&mut self) -> usize {
        std::mem::take(&mut self.touched_since_query)
    }
}

#[cfg(test)]
#[path = "shape_watch_tests.rs"]
mod tests;
