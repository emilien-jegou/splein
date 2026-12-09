// Responsibility: Retained layer-content textures keyed by layer identity.

use super::*;

/// A retained layer-content texture keyed by layer identity.
pub(crate) struct CachedLayer {
    pub(crate) slot: LayerSlot,
    pub(crate) revision: u64,
    pub(crate) scale_q16: u16,
    last_frame: u64,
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

const MAX_CACHED_LAYERS: usize = 64;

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
        while self.cached.len() >= MAX_CACHED_LAYERS {
            let Some(victim) = self
                .cached
                .iter()
                .min_by_key(|(_, entry)| entry.last_frame)
                .map(|(id, _)| *id)
            else {
                break;
            };
            self.cached.remove(&victim);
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
