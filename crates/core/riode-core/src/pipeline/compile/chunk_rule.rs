// Responsibility: The one rule for content chunk boundaries — which children of a node may open a
// retained chunk even though they paint no window — and the paint-order conditions that make it sound.
//
// A chunk root today is a node that clips, hangs absolute, creates a stacking context, or sits under
// an isolating parent. A page of plain cards is therefore **one** chunk, and a change in one card
// re-emits every card: `edit_latency` at 8 000 rows pays `compile_ns` 2.23 ms of a 4.40 ms frame for a
// one-node change.
//
// The boundary the tree already knows is the layout one (`runtime/boundary.rs`): a box whose own size
// is resolved without reading its content cannot be moved by anything beneath it, so its content can be
// baked and replayed on its own. `LayoutNode::splits_content_chunk` is that predicate.
//
// A boundary is only sound where paint order still comes out the same, and that is not free: a
// context's own chunk is emitted **before** its positive-z children (`compile::context`), so a chunk
// root and an inline sibling of the same parent stop interleaving. Two conditions put the order back:
//
//   1. **No inline sibling after a boundary.** Every sibling that follows a content chunk in the same
//      parent must be a chunk root too, so everything painted inside the parent's chunk sits before
//      every child chunk in tree order. `[inline, chunk]` is fine — the inline paints first either
//      way. `[chunk, inline]` is not, and is refused.
//   2. **No boundary under an in-pass band.** A `stroke=` band (an `after_children` stage that stays in
//      the parent's own chunk) is emitted after that chunk's content but before its child chunks, so a
//      boundary beneath it would put the band *under* the content it encloses. Where the band opens a
//      layer instead, it is a stage over the whole captured subtree and the order is safe again.
//
// Both conditions are structural and read only style facts, so they belong in `shape_facts` and the
// partition's epoch watch covers them. Every walk that decides chunk membership calls into this file:
// `Partition::collect`, `compile_node_hierarchy` and the reference `build_stacking_tree`. A rule
// written twice is a rule that drifts, and a drifted chunk rule is wrong pixels rather than slow ones.

use smallvec::SmallVec;

use super::imports::*;

/// Which of a parent's children may open a content chunk, indexed like the child list they were
/// asked about.
///
/// A list of ids would be the obvious return, and every caller would then ask it once per child —
/// which is O(children) per child, i.e. quadratic on exactly the page this rule exists for: 8 000
/// rows under one column cost 10 ms a frame to answer "is this child a boundary", which is more than
/// emitting all eight thousand of them did before the rule existed. Indexed flags make that question
/// an array read.
///
/// The indices are only meaningful against the `children` slice the rule was handed, in that order.
/// Every caller walks its child list in tree order already, so this costs them a counter.
pub(crate) struct ChunkBoundaries {
    /// One flag per child, in the order the caller passed them.
    flags: SmallVec<[bool; 8]>,
}

impl ChunkBoundaries {
    fn none(children: usize) -> Self {
        Self {
            flags: smallvec::smallvec![false; children],
        }
    }

    /// Whether the child at `index` of the list the rule was asked about is a boundary.
    #[inline(always)]
    pub(crate) fn is_boundary(&self, index: usize) -> bool {
        self.flags.get(index).copied().unwrap_or(false)
    }

    /// How many boundaries the parent has.
    pub(crate) fn count(&self) -> usize {
        self.flags.iter().filter(|flag| **flag).count()
    }

    pub(crate) fn is_empty(&self) -> bool {
        !self.flags.iter().any(|flag| *flag)
    }
}

/// The children of `parent` that may open a content chunk, in tree order.
///
/// `children` is the parent's child list, which every caller already holds: collecting it again per
/// node per frame would be a compile-path allocation for a question the caller has the answer to.
///
/// `band_above` says whether an ancestor *within this chunk* paints an in-pass band over the subtree;
/// a boundary beneath one is refused (condition 2), and the parent's own band is checked here rather
/// than by the caller so the two cannot be forgotten separately.
pub(crate) fn content_chunk_children(
    arena: &TreeArena,
    parent: NodeId,
    children: &[NodeId],
    band_above: bool,
) -> ChunkBoundaries {
    let mut picked = ChunkBoundaries::none(children.len());
    if band_above || children.is_empty() || band_in_pass(arena, parent) {
        return picked;
    }
    let isolate = arena.get(parent).style.isolate_children;
    // Backwards, because condition 1 is about what comes *after*: a candidate is refused the moment a
    // later sibling paints inline, and that refusal poisons every earlier candidate too.
    let mut all_later_are_roots = true;
    for (index, &child) in children.iter().enumerate().rev() {
        let node = arena.get(child);
        if node.creates_stacking_context() || isolate || node.owns_paint_window() {
            continue;
        }
        let candidate = node.splits_content_chunk() && !arena.children(child).is_empty();
        if candidate && all_later_are_roots {
            picked.flags[index] = true;
        } else {
            all_later_are_roots = false;
        }
    }
    picked
}

/// The band the flag is threaded from: whether this node paints an `after_children` stage *inside its
/// own chunk* rather than through a layer.
///
/// Three ways it stops being in-pass, and each is a decision some other file already makes:
/// `has_layer` and `requires_isolation` put the stage in a layer of the node's own
/// (`compile::hierarchy::layer_decision`), and a child that paints in a window of its own forces the
/// overlay into a layer too — the `has_overlay && has_context_child` arm.
pub(crate) fn band_in_pass(arena: &TreeArena, id: NodeId) -> bool {
    let node = arena.get(id);
    let paint = &node.style.paint;
    if paint.after_children.is_none() || node.style.has_layer || paint.requires_isolation() {
        return false;
    }
    let isolate = node.style.isolate_children;
    !arena.children(id).iter().any(|&child| {
        let child = arena.get(child);
        child.creates_stacking_context() || isolate || child.owns_paint_window()
    })
}

/// The band flag for a child emitted *inside* its parent's chunk.
#[inline]
pub(crate) fn band_into_inline(arena: &TreeArena, parent_band: bool, child: NodeId) -> bool {
    parent_band || band_in_pass(arena, child)
}

/// The band flag for a child that opens a chunk of its own.
///
/// It starts over: the child's chunk is emitted after the parent's, so a band in the parent cannot sit
/// above anything inside it. Only the child's own band constrains its descendants.
#[inline]
pub(crate) fn band_into_root(arena: &TreeArena, child: NodeId) -> bool {
    band_in_pass(arena, child)
}

#[cfg(test)]
#[path = "chunk_rule_tests.rs"]
mod tests;
