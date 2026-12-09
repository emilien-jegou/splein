// Responsibility: Where a composite lands — the host a retained copy is anchored to, and how the
// open layer stack names it.

use super::*;

/// The frame target, described as a composite host: what a root layer's composite lands on.
#[derive(Clone, Copy)]
pub(crate) struct SurfaceHost<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) extent: (u32, u32),
}

/// Where a composite lands, and therefore where its pixels are both read from and written back.
///
/// A root layer lands on the frame target; a nested one lands on its parent's *content* target,
/// which is a pooled or retained texture at the parent's origin. Both directions of the retained
/// copy go through this, so nesting is a property of the host rather than a second code path.
pub(crate) struct CompositeHost<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) origin: Point,
    pub(crate) extent: (u32, u32),
}

/// Resolves a composite's host from the layer stack: the parent's content target, or the frame
/// target at the root.
///
/// Field-wise rather than `&LayerPool` because the caller holds the retained map mutably at the
/// same time, and both are fields of the same pool.
pub(crate) fn resolve_host<'a>(
    stack: &LayerStackRefs<'a>,
    surface: SurfaceHost<'a>,
) -> CompositeHost<'a> {
    let slot = stack
        .open
        .last()
        .and_then(|parent| stack.slot_of(parent));
    match slot {
        Some(slot) => CompositeHost {
            texture: &slot.texture,
            origin: slot.origin,
            extent: (slot.width, slot.height),
        },
        None => CompositeHost {
            texture: surface.texture,
            origin: Point::new(0.0, 0.0),
            extent: surface.extent,
        },
    }
}

/// The host a composite lands on, from the frame target and the open stack.
///
/// Three sites need it — admission, the store and the restore — and they must resolve it
/// identically, or a copy is planned against one target and issued against another. The fields are
/// passed rather than read through a pool method because the callers hold `retained` mutably at the
/// same time and the borrows have to stay split.
pub(crate) fn host_of<'a>(
    pool: &'a [LayerSlot],
    cached: &'a rustc_hash::FxHashMap<LayerKey, CachedLayer>,
    open: &'a [OpenLayer],
    gpu: &'a WgpuContext,
) -> CompositeHost<'a> {
    resolve_host(
        &LayerStackRefs { pool, cached, open },
        SurfaceHost {
            texture: &gpu.persistent,
            extent: (gpu.target.0, gpu.target.1),
        },
    )
}

/// The pool's fields a host lookup needs, borrowed separately from the retained map.
pub(crate) struct LayerStackRefs<'a> {
    pub(crate) pool: &'a [LayerSlot],
    pub(crate) cached: &'a rustc_hash::FxHashMap<LayerKey, CachedLayer>,
    pub(crate) open: &'a [OpenLayer],
}

impl<'a> LayerStackRefs<'a> {
    /// The content slot for an open layer, whether transient or retained — the same rule
    /// `LayerPool::content_slot` applies, restated here because the borrow is split.
    ///
    /// The returned reference borrows the pool, not this view: the view is a temporary at the
    /// call site and the host outlives it.
    fn slot_of(&self, open: &OpenLayer) -> Option<&'a LayerSlot> {
        match open.cached {
            Some(key) => self.cached.get(&key).map(|entry| &entry.slot),
            None => self.pool.get(open.slot),
        }
    }
}
