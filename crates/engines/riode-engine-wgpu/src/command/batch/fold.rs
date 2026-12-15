// Responsibility: Folding a run of one-program material surfaces into a single draw as it is emitted.

//! The planner already folds surfaces of one program into one op (`plan/run.rs`), and it can only do
//! so *after* the op stream exists: it computes two thousand bounds, sorts two thousand keys and
//! re-copies two thousand ops to discover what the emitter had in hand — one program, disjoint boxes.
//! That is the cost this file removes, at the one moment the boxes are still being placed.
//!
//! The invariant is the planner's, unchanged: members are pairwise disjoint under the padded bound, so
//! drawing them in any order produces identical pixels. Two things are different. The proof is
//! incremental and in emission order, so it costs one index query per element rather than a sort. And
//! its reach is one op: only the tail of the stream is still open, because an op that something else
//! was emitted after is no longer the tail. That is deliberate — folding across an op that sits
//! between two surfaces is exactly the decision that needs the whole stream, which is the planner's
//! job, and it still does it.
//!
//! Why a batch is worth this at all: `material()` derives a surface's scissor from its own region, so
//! two boxes of one paint carry different scissors and never share an op key. With the scissor dropped
//! — which is free when it says nothing the geometry does not — one draw carries every box of the run.

use super::super::imports::*;
use super::plan::{padded, surface_lane_key, RunIndex};
use super::{Batch, Op, Placement};

/// The surface run the emitter is still adding to.
pub(crate) struct SurfaceFold {
    /// The op being added to, when it is still the last one emitted.
    op: Option<usize>,
    /// The lane key every member of the open run shares.
    key: u64,
    /// The placements beyond the op's own box, in emission order.
    rest: Vec<Placement>,
    /// Padded bounds of every member, so a newcomer is compared with the few near it rather than
    /// with all of them.
    index: RunIndex,
}

impl SurfaceFold {
    pub(super) fn new() -> Self {
        Self {
            op: None,
            key: 0,
            rest: Vec::new(),
            index: RunIndex::new(),
        }
    }

    /// Adds one placement to the open run, or answers `false` when it cannot join it.
    ///
    /// `false` is never "unsafe to reorder" — it is "this one is not the same draw", either because
    /// the program differs, because something was emitted after the op, or because the box is not
    /// provably disjoint from the members already in it.
    pub(super) fn add(&mut self, ops: &mut [Op], key: u64, placement: Placement) -> bool {
        // `wrapping_sub` rather than `len - 1`: an empty stream after a rollback must answer
        // "no" rather than panic, and no real op index is `usize::MAX`.
        if self.op != Some(ops.len().wrapping_sub(1)) || self.key != key {
            return false;
        }
        let bounds = padded(placement.region);
        if self.index.overlaps(bounds) {
            return false;
        }
        self.index.insert(bounds);
        self.rest.push(placement);
        // One draw now covers the union of its members, so the scissor it carried for its own box —
        // which was that box, and therefore a no-op — is no longer a clipping decision it can make
        // for the boxes beside it.
        if let Some(Op::SurfaceDirect { scissor, .. }) = ops.last_mut() {
            *scissor = None;
        }
        true
    }

    /// Starts a run on the op at `at`, which must already have been pushed.
    pub(super) fn open(&mut self, at: usize, key: u64, placement: Placement) {
        self.close_without_storing();
        self.op = Some(at);
        self.key = key;
        self.index.insert(padded(placement.region));
    }

    /// Writes the accumulated placements onto the op that draws them, and closes the run.
    pub(super) fn close(&mut self, ops: &mut [Op]) {
        if let Some(at) = self.op {
            if !self.rest.is_empty() {
                if let Some(Op::SurfaceDirect { instances, .. }) = ops.get_mut(at) {
                    *instances = Some(std::mem::take(&mut self.rest).into());
                }
            }
        }
        self.close_without_storing();
    }

    /// Forgets the run without touching the op stream: its bytes were rolled back or are about to be
    /// cleared, so there is nothing left to write them onto.
    pub(super) fn close_without_storing(&mut self) {
        self.op = None;
        self.rest.clear();
        self.index.clear();
    }
}

impl Batch {
    /// Emits one material surface, into the open run when one draw can carry it.
    ///
    /// This is `material()`'s whole decision, in the only place that has both the paint and the op
    /// stream: the lane key says two surfaces are the same *program*, the scissor says the surface
    /// has no state a batch cannot hold for two boxes, and the fold's index says the boxes are
    /// disjoint. With all three, the surface is a placement on the previous draw instead of a draw.
    pub(crate) fn push_surface(
        &mut self,
        region: ResolvedRect,
        content: ResolvedRect,
        paint: LayerPaint,
        scissor: Option<ResolvedRect>,
    ) {
        let placement = Placement { region, content };
        // A scissor equal to the region is what says the ancestor clip does not cut this box; a
        // tighter one is real state one draw cannot hold for two boxes, so it stays its own draw.
        let lane = surface_lane_key(&paint).filter(|_| scissor.is_none_or(|clip| clip == region));
        // The first op of a freshly emitted chunk must not join the one before it: the two belong to
        // different retained streams that happen to share a batch.
        let fresh = std::mem::replace(&mut self.barrier, false);
        let Some(key) = lane else {
            self.fold.close(&mut self.ops);
            self.ops.push(Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
                instances: None,
            });
            return;
        };
        if !fresh && self.fold.add(&mut self.ops, key, placement) {
            return;
        }
        self.fold.close(&mut self.ops);
        self.ops.push(Op::SurfaceDirect {
            region,
            content,
            paint,
            // Its own scissor, which is what the ordinary single-box surface has always carried. It
            // is dropped when a second box joins, because from then on the draw covers a union.
            scissor,
            instances: None,
        });
        let at = self.ops.len() - 1;
        self.fold.open(at, key, placement);
    }
}

#[cfg(test)]
#[path = "fold_tests.rs"]
mod fold_tests;
