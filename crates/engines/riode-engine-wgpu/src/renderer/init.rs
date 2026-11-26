// Responsibility: Initializes the WGPU renderer and updates size-dependent resources.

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
use crate::report::{texture_bytes, GpuAllocation};

use super::{RendererGpuBytes, WgpuRenderer};

/// Cost of one renderer-construction phase: how long it took and what GPU
/// bytes it left allocated.
pub(crate) struct PhaseCost {
    pub elapsed: Duration,
    pub allocated_bytes: u64,
}

/// The renderer plus the cost of the two phases that built it.
pub(crate) struct RendererBuild {
    pub renderer: WgpuRenderer,
    pub pipelines: PhaseCost,
    pub resources: PhaseCost,
}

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
        Self::new_profiled(gpu).renderer
    }

    /// Builds the renderer with per-phase elapsed time and GPU bytes.
    pub(crate) fn new_profiled(gpu: WgpuContext) -> RendererBuild {
        let phase_started = Instant::now();
        let gpu_bytes_before = crate::report::process_gpu_bytes();
        let pipes = create_pipelines(
            &gpu.device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            gpu.config.format,
        );
        let pipelines = PhaseCost {
            elapsed: phase_started.elapsed(),
            allocated_bytes: crate::report::process_gpu_bytes().saturating_sub(gpu_bytes_before),
        };
        let phase_started = Instant::now();
        let gpu_bytes_before = crate::report::process_gpu_bytes();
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
        let gpu_bytes = RendererGpuBytes {
            scroll_scratch: Some(GpuAllocation::texture(texture_bytes(
                gpu.config.width,
                gpu.config.height,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ))),
        };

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
            gpu_bytes,
            gpu,
        };
        RendererBuild {
            renderer,
            pipelines,
            resources: PhaseCost {
                elapsed: phase_started.elapsed(),
                allocated_bytes: crate::report::process_gpu_bytes()
                    .saturating_sub(gpu_bytes_before),
            },
        }
    }

    /// Makes sure the swapchain is configured, and rebuilds the blit
    /// pipeline when a deferred surface configuration chose a different
    /// format than the fallback used at construction.
    ///
    /// Returns false while the window still exposes no surface formats.
    pub fn ensure_swapchain(&mut self) -> bool {
        if !self.gpu.ensure_configured() {
            return false;
        }
        let format = self.gpu.config.format;
        if self.pipes.blit_format != format {
            self.pipes.blit_pipeline = crate::pipeline::create_blit_pipeline(
                &self.gpu.device,
                &self.pipes.blit_layout,
                format,
            );
            self.pipes.blit_format = format;
            self.blit_bg = Self::create_blit_bind_group(
                &self.gpu.device,
                &self.pipes.blit_layout,
                &self.gpu.persistent_view,
            );
            self.clear_next = true;
            self.chunks.clear();
            self.layers.clear();
        }
        true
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
        // `WgpuContext::resize` replaces the persistent target even when the
        // size is unchanged, so the booking is re-derived either way below.
        self.gpu.resize(width, height);
        if ow != self.gpu.config.width || oh != self.gpu.config.height {
            self.scroll_scratch = Self::create_scroll_scratch(
                &self.gpu.device,
                self.gpu.config.width,
                self.gpu.config.height,
            );
            // The scratch pairs with the document target: re-book the scratch.
            // The target itself is re-booked by `WgpuContext::resize`.
            self.gpu_bytes.scroll_scratch = Some(GpuAllocation::texture(texture_bytes(
                self.gpu.config.width,
                self.gpu.config.height,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            )));
            // WGPU bind groups retain the buffer allocation they were created
            // with; replacing this handle would leave cached material/effect
            // groups pointing at stale viewport dimensions. Keep the allocation
            // stable and force upload() to write the resized dimensions.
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
        // Unchanged size: the scratch is kept as-is, and so is the target's
        // booking (the context recreates the texture, not its byte count).
    }
}
