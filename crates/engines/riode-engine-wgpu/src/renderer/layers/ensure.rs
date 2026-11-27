// Responsibility: Growing and releasing the layer pool's filter targets.

use super::super::imports::*;
use super::{make_filter_slot, FilterSlotSpec, LayerPool, LayerSlot, STALE_DEPTH_FRAMES};

impl LayerPool {
    pub(crate) fn ensure_slot(&mut self, spec: FilterSlotSpec<'_>) {
        // A content target is composited, not sampled through a chain.
        let spec = FilterSlotSpec {
            mips: 0,
            mip: None,
            ..spec
        };
        let slot = spec.slot;
        let make = |i: usize| make_filter_slot(&spec, &format!("riode-wgpu-layer-{i}"));
        while self.pool.len() <= slot {
            let i = self.pool.len();
            self.pool.push(make(i));
            self.pool_used.push(self.frame);
            self.booked.push(GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                crate::formats::INTERMEDIATE,
            )));
        }
        self.pool_used[slot] = self.frame;
        if self.pool[slot].width != spec.sw.max(1) || self.pool[slot].height != spec.sh.max(1) {
            encode_census::target_rebuild();
            self.pool[slot] = make(slot);
            self.booked[slot] = GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                crate::formats::INTERMEDIATE,
            ));
        }
    }

    /// Ensures a backdrop snapshot target exists at `slot`.
    pub(crate) fn ensure_backdrop(&mut self, spec: FilterSlotSpec<'_>) {
        let slot = spec.slot;
        let make = |i: usize| make_filter_slot(&spec, &format!("riode-wgpu-backdrop-{i}"));
        let stale = |slot: &LayerSlot| {
            slot.width != spec.sw.max(1)
                || slot.height != spec.sh.max(1)
                || slot.mip_views.len() != spec.mips as usize
        };
        while self.backdrops.len() <= slot {
            let i = self.backdrops.len();
            self.backdrops.push(make(i));
            self.backdrop_used.push(self.frame);
            self.backdrop_booked.push(GpuAllocation::texture(chain_levels_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                crate::formats::INTERMEDIATE,
                spec.mips + 1,
            )));
        }
        self.backdrop_used[slot] = self.frame;
        if stale(&self.backdrops[slot]) {
            encode_census::target_rebuild();
            self.backdrops[slot] = make(slot);
            self.backdrop_booked[slot] = GpuAllocation::texture(chain_levels_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                crate::formats::INTERMEDIATE,
                spec.mips + 1,
            ));
        }
    }

    /// Ensures the ping-pong pair a phase's groups render through, at `depth`.
    ///
    /// Two targets, not one: a group reads the one before it while writing its own, so the
    /// pair is what makes a group boundary a pass boundary.
    pub(crate) fn ensure_scratch(&mut self, spec: FilterSlotSpec<'_>) {
        let spec = FilterSlotSpec {
            mips: 0,
            mip: None,
            ..spec
        };
        let first = spec.slot * 2;
        let make = |index: usize| make_filter_slot(&spec, &format!("riode-wgpu-scratch-{index}"));
        while self.scratch.len() < first + 2 {
            let index = self.scratch.len();
            self.scratch.push(make(index));
            self.scratch_used.push(self.frame);
            self.scratch_booked.push(GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                crate::formats::INTERMEDIATE,
            )));
        }
        let stale = |slot: &LayerSlot| slot.width != spec.sw.max(1) || slot.height != spec.sh.max(1);
        for index in first..first + 2 {
            self.scratch_used[index] = self.frame;
            if stale(&self.scratch[index]) {
                encode_census::target_rebuild();
                self.scratch[index] = make(index);
                self.scratch_booked[index] = GpuAllocation::texture(texture_bytes(
                    spec.sw.max(1),
                    spec.sh.max(1),
                    crate::formats::INTERMEDIATE,
                ));
            }
        }
    }

    /// Releases the trailing depths no frame has reached for [`STALE_DEPTH_FRAMES`].
    ///
    /// Pops from the end so an index keeps meaning the depth it meant: the pools are indexed by
    /// nesting depth, and a hole in the middle would silently move a layer's target. A depth that
    /// is reached again reallocates from the end, which is the same work the first visit did.
    pub(super) fn release_stale_depths(&mut self) {
        let oldest = self.frame.saturating_sub(STALE_DEPTH_FRAMES);
        while self.pool_used.last().is_some_and(|used| *used < oldest) {
            self.pool_used.pop();
            self.pool.pop();
            self.booked.pop();
        }
        while self
            .backdrop_used
            .last()
            .is_some_and(|used| *used < oldest)
        {
            self.backdrop_used.pop();
            self.backdrops.pop();
            self.backdrop_booked.pop();
        }
        while self.scratch_used.last().is_some_and(|used| *used < oldest) {
            self.scratch_used.pop();
            self.scratch.pop();
            self.scratch_booked.pop();
        }
    }
}
