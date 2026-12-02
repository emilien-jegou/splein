// Responsibility: The engine-rendered-texture constructor for `ImageGpu` —
// the adoption path shared by the text-shadow blur stage.

use std::sync::Arc;

use super::ImageGpu;

impl ImageGpu {
    /// Wraps an engine-rendered texture (the text-shadow blur output) as an
    /// image bind: the caller built the view and bind group, the stage's own
    /// cache owns the lifetime, and the byte booking lands in the report.
    pub(crate) fn wrap(
        texture: wgpu::Texture,
        w: u32,
        h: u32,
        key: usize,
        bind: wgpu::BindGroup,
    ) -> Arc<Self> {
        Arc::new(Self {
            _texture: texture,
            _source: Arc::new(Vec::new()),
            bind,
            w,
            h,
            key,
            _gpu: crate::report::GpuAllocation::texture(crate::report::texture_bytes(
                w,
                h,
                wgpu::TextureFormat::Rgba8Unorm,
            )),
        })
    }
}
