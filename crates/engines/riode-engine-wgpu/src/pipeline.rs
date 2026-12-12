// Single responsibility: Rect + glyph + blit pipeline creation and vertex staging.

mod create;
mod disk;
mod vertex;

mod imports {
    pub(super) use crate::counts;
}

pub(crate) use create::create_blit_pipeline;
pub(crate) use create::BlitSpec;
pub(crate) use create::create_pipelines;
pub(crate) use create::glyph_bind_layout;
pub(crate) use create::RENDER_PIPELINE_COUNT;
pub(crate) use disk::PipelineCacheFile;
pub(crate) use vertex::{GlyphVertex, ImageVertex, RectVertex};

/// What every pipeline creation site needs beyond its own description: the device to compile on,
/// and the process cache to record the result into.
///
/// Bundled because they travel together and mean nothing apart — a cache is only useful to a
/// device, and the engine never compiles for one without asking the other.
#[derive(Clone, Copy)]
pub(crate) struct PipelineBuild<'a> {
    pub device: &'a wgpu::Device,
    pub cache: Option<&'a wgpu::PipelineCache>,
}

pub(crate) struct Pipelines {
    /// Damage-base quads, blending disabled: they replace stale pixels
    /// instead of blending over.
    pub rect_replace_pipeline: wgpu::RenderPipeline,
    /// The damage overlay's tint: the same rects, premultiplied-blended over the frame
    /// instead of replacing it. Only used when `RIODE_SHOW_DAMAGE` is on, and drawn after
    /// the frame so it cannot be mistaken for content.
    pub rect_tint_pipeline: wgpu::RenderPipeline,
    pub ortho_layout: wgpu::BindGroupLayout,
    pub blit_layout: wgpu::BindGroupLayout,
    pub blit_pipeline: wgpu::RenderPipeline,
    /// Swapchain format the current blit pipeline targets.
    pub blit_format: wgpu::TextureFormat,
    pub glyph_pipeline: wgpu::RenderPipeline,
    /// The same shader's colour entry over a colour atlas page: the picture is sampled as it is and
    /// only its opacity is scaled, where coverage is tinted by the run's colour.
    pub glyph_colour_pipeline: wgpu::RenderPipeline,
    pub glyph_layout: std::sync::Arc<wgpu::BindGroupLayout>,
    pub glyph_sampler_linear: std::sync::Arc<wgpu::Sampler>,
    pub glyph_sampler_nearest: std::sync::Arc<wgpu::Sampler>,
    pub effect_sampler: wgpu::Sampler,
    pub image_pipeline: wgpu::RenderPipeline,
    /// Tessellated vector paths: the rect shader over a path vertex buffer,
    /// premultiplied alpha blending (a path is content, not a replace).
    pub path_pipeline: wgpu::RenderPipeline,
    /// Layer-composite layout: the layer source texture (textureLoad,
    /// no sampler — blit precedent), with ortho in group 0 like every
    /// scene pipeline.
    pub filter_layout: wgpu::BindGroupLayout,
    /// fullscreen triangle, `textureLoad` tap, blend disabled (each
    /// target is cleared by its load op): src-over of the layer
    /// offscreen onto the parent. Premultiplied blending — scene
    /// targets accumulate premultiplied by construction.
    pub composite_pipeline: wgpu::RenderPipeline,
    /// 2x box downsample of one mip level into the next (`glyph_layout`: view + sampler).
    pub mip_pipeline: wgpu::RenderPipeline,
}
