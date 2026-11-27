// Responsibility: Manages retained offscreen filter texture targets, composite bindings, and nesting stack.

use super::imports::*;

#[path = "layers/cache.rs"]
mod cache;
#[path = "layers/slot.rs"]
mod slot;

pub(crate) use cache::{CachedLayer, CachedSlotSpec};
pub(crate) use slot::{make_filter_slot, max_mips, LayerSlot, MipBindings};

/// Framebuffer geometry of a layer's render target.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LayerTarget {
    /// Device-space position of the target's (0,0) texel.
    pub(crate) origin: Point,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl LayerTarget {
    pub(crate) fn surface(sw: u32, sh: u32) -> Self {
        Self {
            origin: Point::new(0.0, 0.0),
            width: sw,
            height: sh,
        }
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
    /// Set when this layer's content lives in the retained raster cache.
    pub(crate) cached: Option<riode::scene::command::LayerId>,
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
    /// Retained layer-content textures keyed by layer identity.
    pub(crate) cached: rustc_hash::FxHashMap<riode::scene::command::LayerId, CachedLayer>,
    frame: u64,
    /// GPU byte booking per slot, parallel to the pools (slots are never
    /// replaced, only appended and cleared, so they stay aligned).
    booked: Vec<GpuAllocation>,
    backdrop_booked: Vec<GpuAllocation>,
    scratch_booked: Vec<GpuAllocation>,
}

/// Inputs for lazily growing a filter-target pool.
#[derive(Clone, Copy)]
pub(crate) struct FilterSlotSpec<'a> {
    pub device: &'a wgpu::Device,
    pub filter_layout: &'a wgpu::BindGroupLayout,
    pub slot: usize,
    pub sw: u32,
    pub sh: u32,
    pub origin: Point,
    pub src_origin_buf: &'a wgpu::Buffer,
    /// Extra mip levels above 0 to allocate, already capped by [`max_mips`].
    pub mips: u32,
    /// The chain's bind-group resources; `None` leaves the target single-level.
    pub mip: Option<MipBindings<'a>>,
}

impl LayerPool {
    pub(crate) fn new() -> Self {
        Self {
            pool: Vec::new(),
            backdrops: Vec::new(),
            scratch: Vec::new(),
            stack: Vec::new(),
            stale_root_layers: Vec::new(),
            cached: rustc_hash::FxHashMap::default(),
            frame: 0,
            booked: Vec::new(),
            backdrop_booked: Vec::new(),
            scratch_booked: Vec::new(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.pool.clear();
        self.backdrops.clear();
        self.scratch.clear();
        self.stack.clear();
        self.stale_root_layers.clear();
        self.cached.clear();
        self.booked.clear();
        self.backdrop_booked.clear();
        self.scratch_booked.clear();
    }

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
            self.booked.push(GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )));
        }
        if self.pool[slot].width != spec.sw.max(1) || self.pool[slot].height != spec.sh.max(1) {
            self.pool[slot] = make(slot);
            self.booked[slot] = GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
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
            self.backdrop_booked
                .push(GpuAllocation::texture(texture_bytes(
                    spec.sw.max(1),
                    spec.sh.max(1),
                    wgpu::TextureFormat::Rgba8UnormSrgb,
                )));
        }
        if stale(&self.backdrops[slot]) {
            self.backdrops[slot] = make(slot);
            self.backdrop_booked[slot] = GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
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
            self.scratch_booked.push(GpuAllocation::texture(texture_bytes(
                spec.sw.max(1),
                spec.sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )));
        }
        let stale = |slot: &LayerSlot| slot.width != spec.sw.max(1) || slot.height != spec.sh.max(1);
        for index in first..first + 2 {
            if stale(&self.scratch[index]) {
                self.scratch[index] = make(index);
                self.scratch_booked[index] = GpuAllocation::texture(texture_bytes(
                    spec.sw.max(1),
                    spec.sh.max(1),
                    wgpu::TextureFormat::Rgba8UnormSrgb,
                ));
            }
        }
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
                + self.cached.len(),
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
        for entry in self.cached.values() {
            report.allocated_bytes = report.allocated_bytes.saturating_add(texture_bytes(
                entry.slot.width,
                entry.slot.height,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ));
        }
        report
    }
}

impl Default for LayerPool {
    fn default() -> Self {
        Self::new()
    }
}
