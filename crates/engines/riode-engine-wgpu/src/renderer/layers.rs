// Responsibility: Manages retained offscreen filter texture targets, composite bindings, and nesting stack.

use super::imports::*;

#[path = "layers/cache.rs"]
mod cache;
#[path = "layers/copies.rs"]
mod copies;
#[path = "layers/ensure.rs"]
mod ensure;
#[path = "layers/host.rs"]
mod host;
#[path = "layers/retained.rs"]
mod retained;
#[path = "layers/slot.rs"]
mod slot;

pub(crate) use cache::{CachedLayer, CachedSlotSpec};
pub(crate) use retained::{retained_extent, RetainComposite, RetainedKey, RetainedComposite};
pub(crate) use slot::{make_filter_slot, max_mips, LayerSlot, MipBindings};

/// Framebuffer geometry of a layer's render target.
///
/// Two sizes, not one: `width`/`height` are the target's **texels**, and `device_width`/
/// `device_height` are the device-space extent those texels cover. They are equal until a node
/// declares its own resolution (II.7.4). The distinction is what lets the paint pipeline keep its
/// existing contract — the composed vertex stage maps `position / device_extent` into clip space,
/// which normalises the target's size away — while the *scissor* and the texture are in texels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LayerTarget {
    /// Device-space position of the target's (0,0) texel.
    pub(crate) origin: Point,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Device-space width the target covers. `width / device_width` is the resolution ratio.
    pub(crate) device_width: f32,
    pub(crate) device_height: f32,
}

impl LayerTarget {
    pub(crate) fn surface(sw: u32, sh: u32) -> Self {
        Self {
            origin: Point::new(0.0, 0.0),
            width: sw,
            height: sh,
            device_width: sw as f32,
            device_height: sh as f32,
        }
    }

    /// The ratio of texels to device pixels along X: `1.0` unless the node declared otherwise.
    pub(crate) fn resolution(&self) -> f32 {
        if self.device_width <= 0.0 {
            return 1.0;
        }
        self.width as f32 / self.device_width
    }

    /// Whether this target is materialised at anything other than one texel per device pixel.
    pub(crate) fn is_scaled(&self) -> bool {
        self.width as f32 != self.device_width || self.height as f32 != self.device_height
    }

}

pub(crate) struct OpenLayer {
    /// Content target for this layer.
    pub(crate) slot: usize,
    /// Backdrop snapshot target, present only for backdrop-reading layers.
    /// Stored rather than derived (`slot + 1`) so a nested layer can never
    /// alias the parent's snapshot.
    pub(crate) backdrop: Option<usize>,
    /// Size and device origin of the content target. Region-sized layers
    /// render into a `region`-sized texture with this origin.
    pub(crate) target: LayerTarget,
    /// What this layer's mask is cut against, carried from the `BeginLayer` that opened it.
    pub(crate) mask_cut: riode_core::scene::command::MaskCut,
    /// Set when this layer's content lives in the retained raster cache.
    pub(crate) cached: Option<LayerKey>,
    /// Set when this layer is showing a retained *composite*: its body was skipped and the
    /// stored pixels are copied back over the parent.
    pub(crate) retained_composite: Option<LayerKey>,
    /// Set when this layer's finished composite should be kept, with what the cache needs to key
    /// it. `EndLayer` reads it before the layer is popped.
    pub(crate) keep: Option<RetainedKey>,
    /// Whether anything drew into this layer's target.
    ///
    /// A layer is pushed before its pass opens, and the pass can fail to open (a pooled target
    /// whose key left the cache, an ortho ring with no slot). Its clear lives *inside* that pass,
    /// so a layer that never opened holds whatever texture the pool handed back -- another
    /// card's pixels. Compositing it puts those on the parent, which is a card that shows the
    /// wrong content or vanishes. `EndLayer` composites only a layer this flag says drew.
    pub(crate) opened: bool,
}

pub(crate) struct LayerPool {
    pub(crate) pool: Vec<LayerSlot>,
    /// Backdrop snapshots, indexed by nesting depth. Kept separate from
    /// content slots so a nested layer can never overwrite its parent's
    /// snapshot, and so non-effect layers allocate no extra texture.
    pub(crate) backdrops: Vec<LayerSlot>,
    /// Chain scratch, two slots per nesting depth: the ping-pong a phase fuses its groups
    /// through. Allocated only when a phase splits into more than one group, so a fused chain
    /// costs nothing.
    pub(crate) scratch: Vec<LayerSlot>,
    pub(crate) stack: Vec<OpenLayer>,
    pub(crate) stale_root_layers: Vec<ResolvedRect>,
    /// Retained composite outputs, keyed by layer identity: a backdrop-reading layer's finished
    /// pixels, reused while nothing writes into the region it sampled.
    pub(crate) retained: rustc_hash::FxHashMap<LayerKey, RetainedComposite>,
    /// Retained layer-content textures keyed by layer identity.
    pub(crate) cached: rustc_hash::FxHashMap<LayerKey, CachedLayer>,
    frame: u64,
    /// The renderer this pool books its targets into.
    meter: std::sync::Arc<crate::report::GpuMeter>,
    /// GPU byte booking per slot, parallel to the pools (slots are never
    /// replaced, only appended and cleared, so they stay aligned).
    booked: Vec<GpuAllocation>,
    backdrop_booked: Vec<GpuAllocation>,
    scratch_booked: Vec<GpuAllocation>,
    /// Frame each slot was last reached at, parallel to the pools. Depth is content-dependent --
    /// a popover opens six levels deep once -- and without this the pools would keep that frame's
    /// footprint for the life of the process.
    pool_used: Vec<u64>,
    backdrop_used: Vec<u64>,
    scratch_used: Vec<u64>,
}

/// Frames a depth must go unreached before its targets are released.
///
/// Deliberately the same order as the atlas's stale window: long enough that an animation which
/// dips to three levels does not reallocate on every cycle, short enough that a transient deep
/// frame is not permanent.
const STALE_DEPTH_FRAMES: u64 = 120;

/// Inputs for lazily growing a filter-target pool.
#[derive(Clone, Copy)]
pub(crate) struct FilterSlotSpec<'a> {
    pub device: &'a wgpu::Device,
    pub filter_layout: &'a wgpu::BindGroupLayout,
    pub slot: usize,
    pub sw: u32,
    pub sh: u32,
    pub origin: Point,
    /// Device-space extent the slot's texels span. `(sw, sh)` for a target at one texel per
    /// device pixel; smaller for a node that declared a resolution, and for a capture, which
    /// spans its parent's device rect on the parent's grid.
    pub device_extent: (f32, f32),
    pub src_origin_buf: &'a wgpu::Buffer,
    /// Extra mip levels above 0 to allocate, already capped by [`max_mips`].
    pub mips: u32,
    /// The chain's bind-group resources; `None` leaves the target single-level.
    pub mip: Option<MipBindings<'a>>,
}

impl LayerPool {
    pub(crate) fn new(meter: std::sync::Arc<crate::report::GpuMeter>) -> Self {
        Self {
            meter,
            pool: Vec::new(),
            backdrops: Vec::new(),
            scratch: Vec::new(),
            stack: Vec::new(),
            stale_root_layers: Vec::new(),
            cached: rustc_hash::FxHashMap::default(),
            retained: rustc_hash::FxHashMap::default(),
            frame: 0,
            booked: Vec::new(),
            backdrop_booked: Vec::new(),
            scratch_booked: Vec::new(),
            pool_used: Vec::new(),
            backdrop_used: Vec::new(),
            scratch_used: Vec::new(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.pool.clear();
        self.backdrops.clear();
        self.scratch.clear();
        self.stack.clear();
        self.stale_root_layers.clear();
        self.cached.clear();
        // Retained composites are pixels of a target that no longer exists. They outlived
        // `clear()` while nothing could serve them (the region is device px, and a clear follows
        // a resize or a scale change), so the entries were dead weight that the hit test could
        // still answer for. Dropped here, with the rest of the frame's state.
        self.retained.clear();
        self.booked.clear();
        self.backdrop_booked.clear();
        self.scratch_booked.clear();
        self.pool_used.clear();
        self.backdrop_used.clear();
        self.scratch_used.clear();
    }

    /// One of the pair, by depth and parity.
    pub(crate) fn scratch_slot(&self, depth: usize, parity: usize) -> Option<&LayerSlot> {
        self.scratch.get(depth * 2 + parity % 2)
    }

    /// Backdrop target at `slot`, if it has been created.
    pub(crate) fn backdrop(&self, slot: usize) -> Option<&LayerSlot> {
        self.backdrops.get(slot)
    }

    pub(crate) fn parent_view<'a>(
        &'a self,
        persistent: &'a wgpu::TextureView,
    ) -> &'a wgpu::TextureView {
        match self.stack.last() {
            Some(layer) => self.layer_view(layer).unwrap_or(persistent),
            None => persistent,
        }
    }
}

impl LayerPool {
    /// GPU bytes held by retained filter targets.
    #[must_use]
    pub(crate) fn gpu_memory_report(&self) -> GpuMemoryReport {
        let mut report = GpuMemoryReport {
            texture_objects: self.booked.len()
                + self.backdrop_booked.len()
                + self.scratch_booked.len()
                + self.cached.len()
                + self.retained_bytes().0,
            ..GpuMemoryReport::default()
        };
        for allocation in self
            .booked
            .iter()
            .chain(self.backdrop_booked.iter())
            .chain(self.scratch_booked.iter())
        {
            report.allocated_bytes = report.allocated_bytes.saturating_add(allocation.bytes());
        }
        let (_, retained_bytes) = self.retained_bytes();
        report.allocated_bytes = report.allocated_bytes.saturating_add(retained_bytes);
        // The cached layer content, summed by the same function its budget reads — the ceiling and
        // the report cannot disagree about what a cached layer weighs.
        let (_, cached_bytes) = self.cached_bytes();
        report.allocated_bytes = report.allocated_bytes.saturating_add(cached_bytes);
        report
    }
}

impl Default for LayerPool {
    /// An empty pool with a private ledger: a test that builds a pool on its own books into itself
    /// rather than into a renderer that does not exist.
    fn default() -> Self {
        Self::new(std::sync::Arc::new(crate::report::GpuMeter::new()))
    }
}
