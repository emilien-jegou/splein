// Single responsibility: Layout pass execution report recording recomputed, cached, and boundary work.

use super::imports::*;
use smallvec::SmallVec;

/// One independent layout subtree that recomputed this frame, and what it cost.
///
/// A frame's layout total says nothing about where it went: one marker subtree relaid out from
/// scratch and forty nodes served from cache are the same millisecond. This is the attribution —
/// the unit is the boundary, because that is the unit the engine can skip, cache or replay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SubtreeLayout {
    /// The subtree's box in screen coordinates, once it has landed.
    pub(crate) rect: ResolvedRect,
    /// Wall time spent computing it, children included.
    pub(crate) elapsed: Duration,
}

/// One container that laid children outside the tracks it stated, and how many.
///
/// This records **layout** overflow only: content existing where the container allocated no space.
/// The other three overflow facts stay separate on purpose, because they answer different questions
/// and an author usually fixes only one of them:
///
/// - **layout overflow** — this record. A child sits past the last track the container stated across
///   its flow. Nothing grows a track the container did not ask for, so the child exists outside.
/// - **painting overflow** — derived from geometry, not recorded here: a box whose painted area
///   leaves its parent's border box. It may be intentional (a shadow, a badge dropping out of a
///   corner) and it costs nothing until something crops it.
/// - **clipping** — `clip` on the container. Crops painting only; allocation is unchanged, so a
///   clipped child is still the size it was given and this count is unaffected.
/// - **scrolling** — `<scroll>` on the container. Turns the same overflow into a viewport: the
///   content region grows, the visible region does not, and the child becomes reachable.
///
/// A container can have all four at once, none of them, or any subset; each is a different fact and
/// none is inferred from another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayoutOverflow {
    /// The container's own box in screen coordinates.
    pub(crate) rect: ResolvedRect,
    /// How many children lie past the tracks the container stated across its flow.
    pub(crate) items: usize,
}

/// Layout execution result detailing exact work performed this frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct LayoutResult {
    /// Screen-space bounds of nodes whose layout was freshly recomputed.
    pub(crate) recomputed_nodes: Vec<ResolvedRect>,
    /// Screen-space bounds of nodes served directly from cache.
    pub(crate) cached_nodes: Vec<ResolvedRect>,
    /// Screen-space bounds of independent layout boundaries that executed.
    pub(crate) boundary_nodes: Vec<ResolvedRect>,
    /// Total nodes inspected during the layout pass.
    pub(crate) total_nodes: usize,
    /// Every boundary subtree that recomputed, with its own wall time.
    pub(crate) subtrees: Vec<SubtreeLayout>,
    /// Whether any layout calculation was executed.
    pub(crate) laid_out: bool,
    /// Every container that laid children outside the tracks it stated.
    pub(crate) overflows: Vec<LayoutOverflow>,
    /// Overflow counts waiting for their container's box, which does not exist yet when the plan is
    /// made — `engine::finalize_layout` resolves them.
    pending_overflows: SmallVec<[(NodeId, usize); 2]>,
}

impl LayoutResult {
    /// Marks that layout calculation ran this frame, without attributing it to a node.
    ///
    /// The root always recomputes on window resize, so reporting it would drown the
    /// signal this report exists for ("what below the root recomputed"). Callers skip
    /// the root's own box and call this instead.
    #[inline]
    pub(crate) fn mark_laid_out(&mut self) {
        self.laid_out = true;
    }

    /// Where the node being laid out starts in the recomputed list.
    ///
    /// Taken before a node places its children. Everything recorded after the mark is a descendant,
    /// which is what lets [`Self::record_recomputed`] bound its eviction to the subtree instead of
    /// walking the frame's whole list: a page of sibling rows kept every record and paid a scan of
    /// the frame per row, so the report cost O(nodes²) inside the pass it was reporting on.
    #[inline]
    pub(crate) fn subtree_mark(&self) -> usize {
        self.recomputed_nodes.len()
    }

    /// Records a node as recomputed in screen coordinates.
    ///
    /// Keeps only outermost boxes: a node that recomputed subsumes its descendants' reports
    /// (children perform before their parent records, so the parent arrives last and evicts what it
    /// contains). Strict containment only — identical boxes are all kept, so same-geometry siblings
    /// never collapse into one.
    ///
    /// The eviction starts at `subtree_mark`, so it only ever considers this node's descendants. That
    /// is the same answer for everything layout placed inside this box, and the one place it differs
    /// is a record made *before* this subtree began that happens to sit geometrically inside it — an
    /// absolutely placed sibling overlapping this box. That report is kept rather than evicted, which
    /// is the more useful of the two: the sibling did recompute on its own.
    #[inline]
    pub(crate) fn record_recomputed(&mut self, screen_rect: ResolvedRect, subtree_mark: usize) {
        // Splitting the tail off is what bounds the filter: a leaf's tail is empty and allocates
        // nothing, and a container's is exactly the descendants it just placed.
        let from = subtree_mark.min(self.recomputed_nodes.len());
        let placed = self.recomputed_nodes.split_off(from);
        self.recomputed_nodes.extend(
            placed
                .into_iter()
                .filter(|r| !(rect_contains(screen_rect, *r) && screen_rect != *r)),
        );
        self.recomputed_nodes.push(screen_rect);
        self.total_nodes += 1;
        self.laid_out = true;
    }

    /// Records a node as served from cache in screen coordinates.
    #[inline]
    pub(crate) fn record_cached(&mut self, screen_rect: ResolvedRect) {
        self.cached_nodes.push(screen_rect);
        self.total_nodes += 1;
    }

    /// Records an executed 2D layout boundary in screen coordinates.
    #[inline]
    pub(crate) fn record_boundary(&mut self, screen_rect: ResolvedRect) {
        self.boundary_nodes.push(screen_rect);
    }

    /// Remembers a container's overflow count until its own box is known.
    #[inline]
    pub(crate) fn note_overflow(&mut self, node: NodeId, items: usize) {
        self.pending_overflows.push((node, items));
    }

    /// Pairs a container's remembered overflow count with the box it ended up with.
    ///
    /// Called for every node: a node without a pending count records nothing, which is the common
    /// case. The count survives the wait because a container's plan is made before its own box is
    /// arranged — the children say how many there are, the parent says where they live.
    #[inline]
    pub(crate) fn resolve_overflow(&mut self, node: NodeId, rect: ResolvedRect) {
        let Some(at) = self
            .pending_overflows
            .iter()
            .position(|&(owner, _)| owner == node)
        else {
            return;
        };
        let (_, items) = self.pending_overflows.remove(at);
        self.overflows.push(LayoutOverflow { rect, items });
    }

    /// Records one boundary subtree's recompute, in screen coordinates and wall time.
    #[inline]
    pub(crate) fn record_subtree(&mut self, screen_rect: ResolvedRect, elapsed: Duration) {
        self.subtrees.push(SubtreeLayout {
            rect: screen_rect,
            elapsed,
        });
    }
}

/// Whether `outer` strictly contains `inner` as axis-aligned boxes.
fn rect_contains(outer: ResolvedRect, inner: ResolvedRect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.width >= inner.x + inner.width
        && outer.y + outer.height >= inner.y + inner.height
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
