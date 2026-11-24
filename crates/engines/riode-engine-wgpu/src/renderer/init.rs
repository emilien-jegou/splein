use std::time::{Duration, Instant};

use crate::cache::ChunkCache;
use crate::command::Batch;
use crate::context::WgpuContext;
use crate::glyph::atlas::GlyphAtlas;
use crate::glyph::raster::GlyphRasterizer;
use crate::image::ImageCache;
use crate::material_pipeline::MaterialPipelineCache;
use crate::pipeline::create_pipelines;
use crate::renderer::buffers::StagingBuffers;
use crate::renderer::layers::LayerPool;
use crate::renderer::readback::ReadbackBuffer;

use super::WgpuRenderer;

impl WgpuRenderer {
    fn create_blit_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            }],
        })
    }

    fn create_scroll_scratch(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("riode-wgpu-scroll-scratch"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    pub fn new(gpu: WgpuContext) -> Self {
        Self::new_profiled(gpu).0
    }

    pub(crate) fn new_profiled(gpu: WgpuContext) -> (Self, Duration, Duration) {
        let phase_started = Instant::now();
        let pipes = create_pipelines(
            &gpu.device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            gpu.config.format,
        );
        let pipelines_elapsed = phase_started.elapsed();
        let phase_started = Instant::now();
        let buffers = StagingBuffers::new(
            &gpu.device,
            &pipes.ortho_layout,
            gpu.config.width,
            gpu.config.height,
        );
        let blit_bg =
            Self::create_blit_bind_group(&gpu.device, &pipes.blit_layout, &gpu.persistent_view);
        let atlas = GlyphAtlas::new(&gpu.device);
        let scroll_scratch =
            Self::create_scroll_scratch(&gpu.device, gpu.config.width, gpu.config.height);

        let glyph_bg_linear = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-glyph-bg-linear"),
            layout: &pipes.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipes.glyph_sampler_linear),
                },
            ],
        });
        let glyph_bg_nearest = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-glyph-bg-nearest"),
            layout: &pipes.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipes.glyph_sampler_nearest),
                },
            ],
        });

        let renderer = Self {
            buffers,
            rect_upload_shadow: Vec::new(),
            glyph_upload_shadow: Vec::new(),
            image_upload_shadow: Vec::new(),
            ortho_upload_shadow: Vec::new(),
            pipes,
            batch: Batch::new(),
            atlas,
            raster: GlyphRasterizer::new(),
            glyph_bg_linear,
            glyph_bg_nearest,
            blit_bg,
            images: ImageCache::new(&gpu.device),
            scale: 1.0,
            chunks: ChunkCache::default(),
            clear_next: true,
            readback: ReadbackBuffer::new(),
            layers: LayerPool::new(),
            materials: MaterialPipelineCache::default(),
            scroll_scratch,
            gpu,
        };
        (renderer, pipelines_elapsed, phase_started.elapsed())
    }

    pub fn set_scale(&mut self, dsf: f32) {
        self.scale = if dsf.is_finite() {
            dsf.clamp(0.5, 4.0)
        } else {
            1.0
        };
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (ow, oh) = (self.gpu.config.width, self.gpu.config.height);
        self.gpu.resize(width, height);
        if ow != self.gpu.config.width || oh != self.gpu.config.height {
            self.scroll_scratch = Self::create_scroll_scratch(
                &self.gpu.device,
                self.gpu.config.width,
                self.gpu.config.height,
            );
            let (buf, bg) = StagingBuffers::create_ortho(
                &self.gpu.device,
                &self.pipes.ortho_layout,
                self.gpu.config.width,
                self.gpu.config.height,
            );
            self.buffers.ortho_buf = buf;
            self.buffers.ortho_bg = bg;
            self.ortho_upload_shadow.clear();
            self.blit_bg = Self::create_blit_bind_group(
                &self.gpu.device,
                &self.pipes.blit_layout,
                &self.gpu.persistent_view,
            );
            self.clear_next = true;
            self.chunks.clear();
            self.layers.clear();
        }
    }
}
