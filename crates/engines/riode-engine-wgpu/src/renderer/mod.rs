pub mod buffers;
pub mod layers;
pub mod material_runner;
pub mod readback;
pub mod scene_pass;

mod init;
mod present;
mod scene;
mod scene_build;
mod scroll;
mod upload;

use crate::cache::ChunkCache;
use crate::command::Batch;
use crate::context::WgpuContext;
use crate::glyph::atlas::GlyphAtlas;
use crate::glyph::raster::GlyphRasterizer;
use crate::image::ImageCache;
use crate::material_pipeline::MaterialPipelineCache;
use crate::pipeline::Pipelines;
use crate::renderer::buffers::StagingBuffers;
use crate::renderer::layers::LayerPool;
use crate::renderer::readback::ReadbackBuffer;
use crate::report::{GpuAllocation, GpuMemoryReport};

pub struct WgpuRenderer {
    pub gpu: WgpuContext,
    pub pipes: Pipelines,
    pub batch: Batch,
    pub atlas: GlyphAtlas,
    pub raster: GlyphRasterizer,
    pub buffers: StagingBuffers,
    rect_upload_shadow: Vec<u8>,
    glyph_upload_shadow: Vec<u8>,
    image_upload_shadow: Vec<u8>,
    ortho_upload_shadow: Vec<u8>,
    pub glyph_bg_linear: wgpu::BindGroup,
    pub glyph_bg_nearest: wgpu::BindGroup,
    blit_bg: wgpu::BindGroup,
    pub images: ImageCache,
    pub scale: f32,
    pub chunks: ChunkCache,
    pub clear_next: bool,
    pub readback: ReadbackBuffer,
    pub layers: LayerPool,
    pub materials: MaterialPipelineCache,
    scroll_scratch: wgpu::Texture,
    /// GPU byte booking for the texture whose handle this struct owns. Driver
    /// objects still belong to wgpu; the booking only keeps the process total
    /// (see `report.rs`) honest for memory measurement. The persistent target
    /// is booked by `WgpuContext`, which owns that texture.
    gpu_bytes: RendererGpuBytes,
}

#[derive(Default)]
struct RendererGpuBytes {
    scroll_scratch: Option<GpuAllocation>,
}

impl WgpuRenderer {
    /// GPU bytes this renderer holds right now: every texture, buffer, and
    /// pipeline it created, persistent target and scroll scratch included.
    #[must_use]
    pub fn gpu_memory_report(&self) -> GpuMemoryReport {
        let mut report = GpuMemoryReport {
            pipeline_objects: crate::pipeline::RENDER_PIPELINE_COUNT,
            ..GpuMemoryReport::default()
        };
        // The persistent target is the context's allocation; report its size
        // without booking it again.
        report.allocated_bytes = report.allocated_bytes.saturating_add(self.gpu.persistent_bytes());
        report.texture_objects += 1;
        if let Some(scratch) = self.gpu_bytes.scroll_scratch.as_ref() {
            report.allocated_bytes = report.allocated_bytes.saturating_add(scratch.bytes());
            report.texture_objects += 1;
        }
        report.add(self.atlas.gpu_memory_report());
        report.add(self.images.gpu_memory_report());
        report.add(self.buffers.gpu_memory_report());
        report.add(self.layers.gpu_memory_report());
        report.add(self.readback.gpu_memory_report());
        report
    }
}
