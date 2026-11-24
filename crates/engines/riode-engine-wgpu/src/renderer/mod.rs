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
}
