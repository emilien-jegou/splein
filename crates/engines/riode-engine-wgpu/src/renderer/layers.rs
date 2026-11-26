// Responsibility: Manages retained offscreen filter texture targets, composite bindings, and nesting stack.

use super::imports::*;

#[path = "layers/cache.rs"]
mod cache;
pub(crate) use cache::{CachedLayer, CachedSlotSpec};

pub(crate) struct LayerSlot {
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) composite_bg: wgpu::BindGroup,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Device-space origin of the slot's (0,0) texel.
    pub(crate) origin: Point,
}

#[allow(clippy::too_many_arguments)]
fn make_filter_slot(
    device: &wgpu::Device,
    filter_layout: &wgpu::BindGroupLayout,
    w: u32,
    h: u32,
    origin: Point,
    src_origin_buf: &wgpu::Buffer,
    label: &str,
) -> LayerSlot {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&format!("{label}-composite-bg")),
        layout: filter_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: src_origin_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(8),
                }),
            },
        ],
    });

    LayerSlot {
        texture,
        view,
        composite_bg,
        width: w.max(1),
        height: h.max(1),
        origin,
    }
}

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
    pub(crate) stack: Vec<OpenLayer>,
    pub(crate) stale_root_layers: Vec<ResolvedRect>,
    /// Retained layer-content textures keyed by layer identity.
    pub(crate) cached: rustc_hash::FxHashMap<riode::scene::command::LayerId, CachedLayer>,
    frame: u64,
    /// GPU byte booking per slot, parallel to the pools (slots are never
    /// replaced, only appended and cleared, so they stay aligned).
    booked: Vec<GpuAllocation>,
    backdrop_booked: Vec<GpuAllocation>,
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
}

impl LayerPool {
    pub(crate) fn new() -> Self {
        Self {
            pool: Vec::new(),
            backdrops: Vec::new(),
            stack: Vec::new(),
            stale_root_layers: Vec::new(),
            cached: rustc_hash::FxHashMap::default(),
            frame: 0,
            booked: Vec::new(),
            backdrop_booked: Vec::new(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.pool.clear();
        self.backdrops.clear();
        self.stack.clear();
        self.stale_root_layers.clear();
        self.cached.clear();
        self.booked.clear();
        self.backdrop_booked.clear();
    }

    pub(crate) fn ensure_slot(&mut self, spec: FilterSlotSpec<'_>) {
        let FilterSlotSpec {
            device,
            filter_layout,
            slot,
            sw,
            sh,
            origin,
            src_origin_buf,
        } = spec;
        let make = |i: usize| {
            make_filter_slot(
                device,
                filter_layout,
                sw,
                sh,
                origin,
                src_origin_buf,
                &format!("riode-wgpu-layer-{i}"),
            )
        };
        while self.pool.len() <= slot {
            let i = self.pool.len();
            self.pool.push(make(i));
            self.booked.push(GpuAllocation::texture(texture_bytes(
                sw.max(1),
                sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )));
        }
        if self.pool[slot].width != sw.max(1) || self.pool[slot].height != sh.max(1) {
            self.pool[slot] = make(slot);
            self.booked[slot] = GpuAllocation::texture(texture_bytes(
                sw.max(1),
                sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ));
        }
    }

    /// Ensures a backdrop snapshot target exists at `slot`.
    pub(crate) fn ensure_backdrop(&mut self, spec: FilterSlotSpec<'_>) {
        let FilterSlotSpec {
            device,
            filter_layout,
            slot,
            sw,
            sh,
            origin,
            src_origin_buf,
        } = spec;
        let make = |i: usize| {
            make_filter_slot(
                device,
                filter_layout,
                sw,
                sh,
                origin,
                src_origin_buf,
                &format!("riode-wgpu-backdrop-{i}"),
            )
        };
        while self.backdrops.len() <= slot {
            let i = self.backdrops.len();
            self.backdrops.push(make(i));
            self.backdrop_booked
                .push(GpuAllocation::texture(texture_bytes(
                    sw.max(1),
                    sh.max(1),
                    wgpu::TextureFormat::Rgba8UnormSrgb,
                )));
        }
        if self.backdrops[slot].width != sw.max(1) || self.backdrops[slot].height != sh.max(1) {
            self.backdrops[slot] = make(slot);
            self.backdrop_booked[slot] = GpuAllocation::texture(texture_bytes(
                sw.max(1),
                sh.max(1),
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ));
        }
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
            texture_objects: self.booked.len() + self.backdrop_booked.len() + self.cached.len(),
            ..GpuMemoryReport::default()
        };
        for allocation in self.booked.iter().chain(self.backdrop_booked.iter()) {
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
