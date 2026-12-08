// Single responsibility: Layout pass execution report recording recomputed, cached, and boundary work.

use super::imports::*;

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

    /// Records a node as recomputed in screen coordinates.
    ///
    /// Keeps only outermost boxes: a node that recomputed subsumes its descendants'
    /// reports (children perform before their parent records, so the parent arrives
    /// last and evicts what it contains). Strict containment only — identical boxes
    /// are all kept, so same-geometry siblings never collapse into one.
    #[inline]
    pub(crate) fn record_recomputed(&mut self, screen_rect: ResolvedRect) {
        self.recomputed_nodes
            .retain(|r| !(rect_contains(screen_rect, *r) && screen_rect != *r));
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
