// Responsibility: The engine-rendered-texture constructor for `ImageGpu` —
// the adoption path shared by the text-shadow blur stage.

use std::sync::Arc;

use super::ImageGpu;

/// An engine-rendered texture, ready to be adopted as an image bind.
pub(crate) struct Rendered<'a> {
    /// The ledger this texture books into.
    pub meter: &'a Arc<crate::report::GpuMeter>,
    pub texture: wgpu::Texture,
    pub w: u32,
    pub h: u32,
    pub key: usize,
    pub bind: wgpu::BindGroup,
}

impl ImageGpu {
    /// Wraps an engine-rendered texture (the text-shadow blur output) as an
    /// image bind: the caller built the view and bind group, the stage's own
    /// cache owns the lifetime, and the byte booking lands in the report.
    pub(crate) fn wrap(rendered: Rendered<'_>) -> Arc<Self> {
        let Rendered {
            meter,
            texture,
            w,
            h,
            key,
            bind,
        } = rendered;
        Arc::new(Self {
            texture,
            _source: None,
            bind,
            w,
            h,
            key,
            generation: std::sync::atomic::AtomicU64::new(0),
            _gpu: crate::report::GpuAllocation::texture(
                meter,
                crate::report::texture_bytes(w, h, wgpu::TextureFormat::Rgba8Unorm),
            ),
        })
    }
}
