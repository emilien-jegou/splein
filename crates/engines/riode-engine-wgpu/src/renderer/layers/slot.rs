// Responsibility: One layer render target: its texture, the views a pass or a shader needs, and
// the bind groups that address it.

use super::*;

pub(crate) struct LayerSlot {
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) composite_bg: wgpu::BindGroup,
    /// Level 0 alone: the attachment view. A pass target must have exactly one mip level,
    /// while `view` spans the whole chain so a stage can sample it with a LOD.
    pub(crate) render_view: wgpu::TextureView,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Device-space origin of the slot's (0,0) texel.
    pub(crate) origin: Point,
    /// Device-space extent those texels span. `width / device_extent.0` is the slot's
    /// resolution: one texel per device pixel unless a node or a parent declared otherwise.
    pub(crate) device_extent: (f32, f32),
    /// One view per level above 0, empty when this slot is not a mip-carrying target.
    pub(crate) mip_views: Vec<wgpu::TextureView>,
    /// One bind group per level above 0, each sampling the level below it.
    pub(crate) mip_bgs: Vec<wgpu::BindGroup>,
}

/// What a slot needs to build one bind group per mip level.
///
/// The source level of a downsample is chosen by binding that level's view, so the layout
/// carries a plain texture + filtering sampler and the pipeline stays single.
#[derive(Clone, Copy)]
pub(crate) struct MipBindings<'a> {
    pub(crate) layout: &'a wgpu::BindGroupLayout,
    pub(crate) sampler: &'a wgpu::Sampler,
}

impl MipBindings<'_> {
    fn bind(self, device: &wgpu::Device, label: &str, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(self.sampler),
                },
            ],
        })
    }
}

/// Deepest chain a `width x height` target can carry: levels halve with a one-texel floor.
pub(crate) fn max_mips(width: u32, height: u32) -> u32 {
    let longest = width.max(height).max(1);
    u32::BITS - 1 - longest.leading_zeros()
}

pub(crate) fn make_filter_slot(spec: &FilterSlotSpec<'_>, label: &str) -> LayerSlot {
    let FilterSlotSpec {
        device,
        filter_layout,
        sw: w,
        sh: h,
        origin,
        device_extent,
        src_origin_buf,
        mips,
        ..
    } = *spec;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: mips + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: super::super::super::formats::INTERMEDIATE,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let render_view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some(&format!("{label}-l0")),
        mip_level_count: Some(1),
        ..Default::default()
    });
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
                    size: wgpu::BufferSize::new(16),
                }),
            },
        ],
    });

    let mut mip_views = Vec::with_capacity(mips as usize);
    let mut mip_bgs = Vec::with_capacity(mips as usize);
    if let (true, Some(bindings)) = (mips > 0, spec.mip) {
        for level in 1..=mips {
            let level_view = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some(&format!("{label}-mip{level}")),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            // Level N reads level N-1: level 0 first, then the chain it has built. The
            // source must be a single-level view: binding the whole-range view would mark
            // the level this pass renders into as a resource of the same pass.
            let source = mip_views.last().unwrap_or(&render_view);
            let bg = bindings.bind(device, &format!("{label}-mip{level}-bg"), source);
            mip_views.push(level_view);
            mip_bgs.push(bg);
        }
    }

    LayerSlot {
        texture,
        view,
        composite_bg,
        render_view,
        width: w.max(1),
        height: h.max(1),
        origin,
        device_extent,
        mip_views,
        mip_bgs,
    }
}

impl LayerSlot {
    /// Capture texels per device pixel along X: what a pass's device-px radius has to cross to
    /// reach this slot's own grid.
    pub(crate) fn resolution(&self) -> f32 {
        if self.device_extent.0 <= 0.0 {
            return 1.0;
        }
        self.width as f32 / self.device_extent.0
    }
}
