// Responsibility: Retained layer-content textures keyed by layer identity.

use super::*;

/// A retained layer-content texture keyed by layer identity.
pub(crate) struct CachedLayer {
    pub(crate) slot: LayerSlot,
    pub(crate) revision: u64,
    pub(crate) scale_q16: u16,
    last_frame: u64,
}

impl CachedLayer {
    /// GPU bytes this entry holds: one texture at the layer's extent, no mip chain.
    ///
    /// The same sum the memory report books, because the budget and the report have to be the same
    /// number: a ceiling computed one way and printed another is two ceilings.
    fn bytes(&self) -> u64 {
        texture_bytes(
            self.slot.width,
            self.slot.height,
            crate::formats::INTERMEDIATE,
        )
    }
}

/// The keys a store has to drop so the retained content fits both ceilings.
///
/// Weights and stamps rather than `CachedLayer` values, because an entry owns a `wgpu::Texture` and
/// a policy that can only be exercised with a device is one nothing runs in CI. Everything the rule
/// says is in this arithmetic: least-recently-*shown* goes first (an entry's stamp is the frame it
/// was last reached, not created), and the entry being stored is never a victim — a frame that
/// cached a layer and immediately evicted it would re-render it every frame and still miss.
fn over_budget(entries: &[(LayerKey, u64, u64)], keep: LayerKey) -> Vec<LayerKey> {
    let mut victims: Vec<(LayerKey, u64, u64)> = entries
        .iter()
        .filter(|(key, _, _)| *key != keep)
        .copied()
        .collect();
    victims.sort_by_key(|(_, _, last_frame)| *last_frame);

    let mut count = entries.len();
    let mut bytes = entries
        .iter()
        .map(|(_, bytes, _)| *bytes)
        .fold(0u64, u64::saturating_add);
    let mut dropped = Vec::new();
    let mut victims = victims.into_iter();
    while count > MAX_CACHED_LAYERS || bytes > MAX_CACHED_LAYER_BYTES {
        let Some((key, weight, _)) = victims.next() else {
            break;
        };
        dropped.push(key);
        count -= 1;
        bytes = bytes.saturating_sub(weight);
    }
    dropped
}

/// Inputs for creating or refreshing a retained layer target.
pub(crate) struct CachedSlotSpec<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) filter_layout: &'a wgpu::BindGroupLayout,
    pub(crate) key: LayerKey,
    pub(crate) revision: u64,
    pub(crate) scale_q16: u16,
    pub(crate) sw: u32,
    pub(crate) sh: u32,
    pub(crate) origin: Point,
    pub(crate) device_extent: (f32, f32),
    pub(crate) src_origin_buf: &'a wgpu::Buffer,
}

/// Cap on retained layer content, in entries.
///
/// A hard stop, not the ceiling's meaning — see [`MAX_CACHED_LAYER_BYTES`] — because a page of tiny
/// layers would otherwise keep thousands of them free and only the map's bookkeeping would notice.
const MAX_CACHED_LAYERS: usize = 64;

/// Cap on retained layer content, in bytes: the number the entry count above was always standing
/// in for.
///
/// A cached layer is a texture at the layer's own extent, so sixty-four of them is anywhere from a
/// few megabytes of card bodies to a hundred and fifty of viewport-sized targets — 1024×600 in
/// `INTERMEDIATE` is 2.4 MB at density 1, four times that at 2. Sixty-four mebibytes holds about
/// two dozen of those at 1× and all sixty-four card-sized ones inside 10 MB, which is the shape the
/// entry cap was for. Derived from that card-sized page, the way `MAX_RETAINED_BYTES` is derived
/// from the composite it bounds, and measured with [`LayerPool::cached_bytes`] — the same function
/// the memory report prints, because a budget counted one way and reported another is two budgets.
const MAX_CACHED_LAYER_BYTES: u64 = 64 * 1024 * 1024;

impl LayerPool {
    pub(crate) fn next_frame(&mut self) {
        self.frame += 1;
        self.release_stale_depths();
        self.release_stale_retained();
    }

    /// Ensures a retained target exists at the current size. Returns `true`
    /// when the retained content is still valid for this revision/scale.
    pub(crate) fn ensure_cached(&mut self, spec: CachedSlotSpec<'_>) -> bool {
        let frame = self.frame;
        if let Some(entry) = self.cached.get_mut(&spec.key) {
            if entry.slot.width == spec.sw.max(1) && entry.slot.height == spec.sh.max(1) {
                entry.last_frame = frame;
                // The size matched, so the grid is reusable — but *where* that grid sits is the
                // one thing a retained layer cannot keep from last time: a layer that moved has
                // to travel with its texels (`place_cached`'s rule, and `acquire_slot`'s).
                entry.slot.origin = spec.origin;
                entry.slot.device_extent = spec.device_extent;
                return entry.revision == spec.revision && entry.scale_q16 == spec.scale_q16;
            }
        }
        let slot = make_filter_slot(
            &FilterSlotSpec {
                device: spec.device,
                filter_layout: spec.filter_layout,
                slot: 0,
                sw: spec.sw,
                sh: spec.sh,
                origin: spec.origin,
                device_extent: spec.device_extent,
                src_origin_buf: spec.src_origin_buf,
                mips: 0,
                mip: None,
            },
            &format!("riode-wgpu-cached-layer-{}-{}", spec.key.id.0, spec.key.ordinal),
        );
        if let Some(entry) = self.cached.get_mut(&spec.key) {
            entry.slot = slot;
            entry.revision = spec.revision;
            entry.scale_q16 = spec.scale_q16;
            entry.last_frame = frame;
            return false;
        }
        self.cached.insert(
            spec.key,
            CachedLayer {
                slot,
                revision: spec.revision,
                scale_q16: spec.scale_q16,
                last_frame: frame,
            },
        );
        let weights: Vec<(LayerKey, u64, u64)> = self
            .cached
            .iter()
            .map(|(key, entry)| (*key, entry.bytes(), entry.last_frame))
            .collect();
        for victim in over_budget(&weights, spec.key) {
            self.cached.remove(&victim);
        }
        false
    }

    /// Non-destructive hit test for a retained layer; refreshes its LRU stamp.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cached_hit(
        &mut self,
        key: LayerKey,
        revision: u64,
        scale_q16: u16,
        width: u32,
        height: u32,
        reference: bool,
    ) -> bool {
        if reference {
            return false;
        }
        let frame = self.frame;
        let Some(entry) = self.cached.get_mut(&key) else {
            return false;
        };
        let hit = entry.revision == revision
            && entry.scale_q16 == scale_q16
            && entry.slot.width == width.max(1)
            && entry.slot.height == height.max(1);
        if hit {
            entry.last_frame = frame;
        }
        hit
    }

    pub(crate) fn cached_slot(&self, key: LayerKey) -> Option<&LayerSlot> {
        self.cached.get(&key).map(|entry| &entry.slot)
    }

    /// Entries and booked bytes of the cached layer content: the memory report's row, and the
    /// budget's own reading.
    pub(crate) fn cached_bytes(&self) -> (usize, u64) {
        let bytes = self
            .cached
            .values()
            .map(CachedLayer::bytes)
            .fold(0u64, u64::saturating_add);
        (self.cached.len(), bytes)
    }

    /// Says where a cached layer sits this frame.
    ///
    /// A retained layer owns a texture whose texels are the layer's *content*, drawn into it once in
    /// the layer's own coordinates; the slot's origin is the only thing that says where that
    /// content currently lands on screen. So a hit is not a hit unless the entry is moved to the
    /// frame's target: a layer whose content did not change but which scrolled is exactly the case
    /// this cache exists for, and leaving its origin behind composites the content at the position
    /// it had when it was last rendered — a card body separated from its own text by however far
    /// it has travelled, snapping back the moment anything invalidates the content.
    pub(crate) fn place_cached(&mut self, key: LayerKey, origin: Point, device_extent: (f32, f32)) {
        if let Some(entry) = self.cached.get_mut(&key) {
            entry.slot.origin = origin;
            entry.slot.device_extent = device_extent;
        }
    }

    /// The content slot for an open layer, whether transient or retained.
    pub(crate) fn content_slot(&self, open: &OpenLayer) -> Option<&LayerSlot> {
        match open.cached {
            Some(key) => self.cached_slot(key),
            None => self.pool.get(open.slot),
        }
    }

    pub(crate) fn layer_view<'a>(&'a self, open: &OpenLayer) -> Option<&'a wgpu::TextureView> {
        self.content_slot(open).map(|slot| &slot.render_view)
    }
}

#[cfg(test)]
#[path = "cache/tests.rs"]
mod tests;
