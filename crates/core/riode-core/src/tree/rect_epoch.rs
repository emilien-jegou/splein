// Responsibility: The version a node's drawn box carries, aggregated over its subtree.

/// How far a node's drawn box — and every drawn box beneath it — has moved since the last paint.
///
/// The damage walk is the pass that decides how much of the document a frame repaints, and this is
/// the fact it prunes on. Two things have to hold before a subtree can be skipped: its pixels did not
/// move, and its pixels did not change. The dirty flags answer the second — `SUBTREE_DIRTY` is set on
/// every ancestor of a marked node and cleared by compile, so "no flags" is a per-frame answer — but
/// they cannot answer the first, because a pure translation deliberately marks nothing: `place_child`
/// skips the mark when only `x`/`y` changed, since the child lays out against the same size and the
/// cached path still refreshes absolute geometry. A reflow therefore moves *clean* rows, and the
/// walk's own `old != full` comparison (`accumulate_own_damage`) is the only thing that repaints where
/// they used to be. That comparison is what the walk costs, so it cannot also be what proves the walk
/// unnecessary. Hence a witness that costs one comparison instead.
///
/// `subtree` is the largest stamp anywhere in this node's subtree, its own box included. It is
/// carried up at the *write* rather than folded during the walk the walk is meant to shorten, which
/// is the whole point: "did anything under this node move?" is O(1) at the node it is asked about.
/// `painted` is that aggregate as of the last paint, so `settled` means "nothing under here has moved
/// since the pixels on screen were drawn".
///
/// The stamps are `TreeArena::tx_frame`'s own values — a door that moves a box bumps that frame (the
/// cached absolute transforms are stale the moment it moves) and stamps what it moved with the value
/// it bumped to, so the two epochs cannot drift apart. There is no sequence of their own to keep in
/// step, and no early exit in the lift either: every stamp is larger than every earlier one, so the
/// walk up to the root is the price of the answer being free at the top.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RectEpoch {
    /// The largest stamp anywhere in this node's subtree, this node's own box included.
    subtree: u64,
    /// `subtree` as it stood when this node was last painted.
    painted: u64,
}

impl RectEpoch {
    /// Records that a box in this node's subtree was stamped `epoch`.
    ///
    /// A max, not an assignment: an ancestor may already carry a larger stamp from a sibling,
    /// and its aggregate is the union of its children's, so only the later value may win.
    pub(crate) fn note(&mut self, epoch: u64) {
        self.subtree = self.subtree.max(epoch);
    }

    /// Acknowledges the aggregate as painted: everything under this node is on screen as laid out.
    ///
    /// Only a walk that reached this node may say so — it is the claim the prune trusts, so a
    /// skipped subtree keeps the value its commit left behind, which is exactly why it can be
    /// skipped again.
    pub(crate) fn commit(&mut self) {
        self.painted = self.subtree;
    }

    /// Whether nothing in this subtree has moved since the pixels on screen were drawn.
    pub(crate) fn settled(&self) -> bool {
        self.subtree == self.painted
    }

    /// The aggregate as a number, for the debug cross-check's own message and for a test that has to
    /// say *which* write moved it.
    #[cfg(any(debug_assertions, test))]
    pub(crate) fn aggregate(&self) -> u64 {
        self.subtree
    }
}

#[cfg(test)]
#[path = "rect_epoch_tests.rs"]
mod rect_epoch_tests;
