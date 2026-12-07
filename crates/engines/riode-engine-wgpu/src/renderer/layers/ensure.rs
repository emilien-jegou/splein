// Responsibility: Growing and releasing the layer pool's filter targets.

use super::super::imports::*;
use super::{make_filter_slot, FilterSlotSpec, LayerPool, LayerSlot, STALE_DEPTH_FRAMES};

/// Distinct content sizes kept resident.
///
/// A region target is small and the set of sizes a frame asks for is small, so keeping them
/// apart is what stops a card paying for the card drawn before it. Past this many, the least
/// recently used free slot is recycled instead of holding a texture per size.
const MAX_CONTENT_SLOTS: usize = 16;

/// Distinct capture shapes kept resident.
///
/// A capture is now the layer's own rect rounded outward to a class rather than the parent's whole
/// surface — a card-sized snapshot is a few hundred kilobytes where a surface-sized one was eight
/// megabytes — so the pool can afford more shapes than the four it kept when each one was the
/// screen. It has to: a scene of differently sized cards asks for several classes, and recycling a
/// slot per card per frame would rebuild textures (`encode_census::target_rebuild`) that this is
/// meant to save. Eight region-sized captures are still a fraction of the four this replaced.
const MAX_CAPTURE_SLOTS: usize = 8;

/// The slot a request takes: the size it already has, else a new one while the pool is under
/// `limit`, else the least recently used slot no open layer is holding.
///
/// `None` means the pool should grow. Recycling only once the pool is at its limit is what keeps
/// a scene of eight differently sized cards from thrashing one texture: each size keeps its own
/// slot across frames, and a size that stops appearing is released by
/// [`LayerPool::release_stale_depths`] like any other unused target.
fn choose(
    used: &[u64],
    busy: &[usize],
    limit: usize,
    fits: impl Fn(usize) -> bool,
) -> Option<usize> {
    if let Some(index) = (0..used.len()).find(|index| fits(*index) && !busy.contains(index)) {
        return Some(index);
    }
    if used.len() < limit {
        return None;
    }
    (0..used.len())
        .filter(|index| !busy.contains(index))
        .min_by_key(|index| used[*index])
}

impl LayerPool {
    /// The content target a `w x h` region renders into, sized for it.
    ///
    /// Slots used to *be* the nesting depth, so every top-level layer took slot 0 and a scene
    /// with twelve differently sized cards reallocated that texture twelve times a frame — a
    /// GPU texture, its views and its bind groups each time. A slot is now chosen by the size
    /// it already has; a differently sized free slot is recycled only when no sized one fits.
    pub(crate) fn acquire_slot(&mut self, spec: FilterSlotSpec<'_>) -> usize {
        // A content target is composited, not sampled through a chain.
        let spec = FilterSlotSpec {
            mips: 0,
            mip: None,
            ..spec
        };
        let (w, h) = (spec.sw.max(1), spec.sh.max(1));
        let busy: Vec<usize> = self.stack.iter().map(|layer| layer.slot).collect();
        let fits = |index: usize| self.pool[index].width == w && self.pool[index].height == h;
        let Some(index) = choose(&self.pool_used, &busy, MAX_CONTENT_SLOTS, fits) else {
            let index = self.pool.len();
            self.pool
                .push(make_filter_slot(&spec, &format!("riode-wgpu-layer-{index}")));
            self.pool_used.push(self.frame);
            self.booked.push(GpuAllocation::texture(&self.meter, texture_bytes(
                w,
                h,
                crate::formats::INTERMEDIATE,
            )));
            return index;
        };
        self.pool_used[index] = self.frame;
        if self.pool[index].width != w || self.pool[index].height != h {
            encode_census::target_rebuild();
            self.pool[index] = make_filter_slot(&spec, &format!("riode-wgpu-layer-{index}"));
            self.booked[index] = GpuAllocation::texture(&self.meter, texture_bytes(
                w,
                h,
                crate::formats::INTERMEDIATE,
            ));
        } else {
            // Same grid, different place on screen: the origin is metadata, the texels are not
            // addressed by it, so a sized match needs no reallocation.
            self.pool[index].origin = spec.origin;
            self.pool[index].device_extent = spec.device_extent;
        }
        index
    }

    /// The backdrop snapshot a `sw x sh` capture with `mips` levels copies into.
    ///
    /// A capture is live state while its layer is open — a nested layer must not overwrite its
    /// parent's snapshot — so a slot an open layer holds is never handed out. Beyond that the
    /// rule is [`LayerPool::acquire_slot`]'s: match the size and the chain depth, do not
    /// reallocate what already fits.
    pub(crate) fn acquire_backdrop(&mut self, spec: FilterSlotSpec<'_>) -> usize {
        let (w, h) = (spec.sw.max(1), spec.sh.max(1));
        let busy: Vec<usize> = self.stack.iter().filter_map(|layer| layer.backdrop).collect();
        let fits = |index: usize| {
            self.backdrops[index].width == w
                && self.backdrops[index].height == h
                && self.backdrops[index].mip_views.len() == spec.mips as usize
        };
        let Some(index) = choose(&self.backdrop_used, &busy, MAX_CAPTURE_SLOTS, fits) else {
            let index = self.backdrops.len();
            self.backdrops
                .push(make_filter_slot(&spec, &format!("riode-wgpu-backdrop-{index}")));
            self.backdrop_used.push(self.frame);
            self.backdrop_booked.push(GpuAllocation::texture(&self.meter, chain_levels_bytes(
                w,
                h,
                crate::formats::INTERMEDIATE,
                spec.mips + 1,
            )));
            return index;
        };
        self.backdrop_used[index] = self.frame;
        let stale = !fits(index);
        // The capture is a copy of whatever the parent is now: its rect and grid travel with
        // the slot even when the texel count happened to match.
        self.backdrops[index].origin = spec.origin;
        self.backdrops[index].device_extent = spec.device_extent;
        if stale {
            encode_census::target_rebuild();
            self.backdrops[index] = make_filter_slot(&spec, &format!("riode-wgpu-backdrop-{index}"));
            self.backdrop_booked[index] = GpuAllocation::texture(&self.meter, chain_levels_bytes(
                w,
                h,
                crate::formats::INTERMEDIATE,
                spec.mips + 1,
            ));
        }
        index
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
            self.scratch_booked.push(GpuAllocation::texture(&self.meter, texture_bytes(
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
                self.scratch_booked[index] = GpuAllocation::texture(&self.meter, texture_bytes(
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
