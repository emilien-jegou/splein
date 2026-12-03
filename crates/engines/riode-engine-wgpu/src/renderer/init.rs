// Responsibility: Initializes the WGPU renderer and updates size-dependent resources.

use std::time::{Duration, Instant};

use super::imports::*;
use super::{ReadbackBuffer, RendererGpuBytes, WgpuRenderer};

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
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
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
            format: crate::formats::INTERMEDIATE,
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
            crate::formats::INTERMEDIATE,
            gpu.config.format,
            gpu.render_scale,
            gpu.pipeline_cache.handle(),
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
            Self::create_blit_bind_group(
                &gpu.device,
                &pipes.blit_layout,
                &gpu.persistent_view,
                &pipes.effect_sampler,
            );
        let atlas = GlyphAtlas::new(
            &gpu.device,
            pipes.glyph_layout.clone(),
            pipes.glyph_sampler_linear.clone(),
            pipes.glyph_sampler_nearest.clone(),
        );
        let scroll_scratch =
            Self::create_scroll_scratch(&gpu.device, gpu.target.0, gpu.target.1);
        let gpu_bytes = RendererGpuBytes {
            scroll_scratch: Some(GpuAllocation::texture(texture_bytes(
                gpu.target.0,
                gpu.target.1,
                crate::formats::INTERMEDIATE,
            ))),
        };
        // Reference mode: every pass materialises through its own group. Only ever turned *on*
        // here -- a constructor that also turned it off would silently undo a caller that set the
        // switch itself, which is exactly how the probe that motivated it first passed for the
        // wrong reason.
        if std::env::var_os("RIODE_REFERENCE").is_some() {
            riode_primitives::force_one_group_per_pass(true);
        }
        let renderer = Self {
            buffers,
            rect_upload_shadow: Vec::new(),
            glyph_upload_shadow: Vec::new(),
            image_upload_shadow: Vec::new(),
            path_upload_shadow: Vec::new(),
            ortho_upload_shadow: Vec::new(),
            pipes,
            batch: Batch::new(),
            atlas,
            raster: GlyphRasterizer::new(),
            blit_bg,
            images: ImageCache::new(&gpu.device),
            scale: 1.0,
            chunks: ChunkCache::default(),
            clear_next: true,
            readback: ReadbackBuffer::new(),
            layers: LayerPool::new(),
            plan_recording: std::env::var_os("RIODE_TRACE_FRAME").is_some(),
            last_census: None,
            last_coverage: SourceCoverage::default(),
            last_encode: None,
            damage_overlay: crate::context::damage_overlay_from_env(),
            damage_tint: None,
            materials: MaterialPipelineCache::default().with_cache(gpu.pipeline_cache.handle()),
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
                self.gpu.render_scale,
                self.gpu.pipeline_cache.handle(),
            );
            self.pipes.blit_format = format;
            self.blit_bg = Self::create_blit_bind_group(
                &self.gpu.device,
                &self.pipes.blit_layout,
                &self.gpu.persistent_view,
                &self.pipes.effect_sampler,
            );
            self.clear_next = true;
            self.chunks.clear();
            self.layers.clear();
        }
        true
    }

    /// Sets the density (`RIODE_SCALE` or the window's factor) and folds the supersampling
    /// factor into it, so every shader sees finer device pixels and no coordinate math
    /// changes.
    pub fn set_scale(&mut self, dsf: f32) {
        let density = if dsf.is_finite() {
            dsf.clamp(0.5, 4.0)
        } else {
            1.0
        };
        self.scale = density * self.gpu.render_scale;
        // The one approximation the *engine* chooses rather than a pass: at a scale other
        // than one, every node is rendered off the display grid and reconstructed by the
        // present blit. A trace that named the ports' shortcuts and not this one would be
        // reporting half the error in the frame.
        if riode::runtime::frame_trace::enabled() {
            let approximation = if (self.gpu.render_scale - 1.0).abs() > 1e-6 {
                "scaled-node"
            } else {
                "exact"
            };
            let resolve = riode::foundation::Resample::for_ratio(self.gpu.render_scale);
            riode::runtime::frame_trace::event(
                "scale",
                format_args!(
                    "density={density} render_scale={} device_scale={} resolve={} taps={} \
                     approximations={approximation}",
                    self.gpu.render_scale,
                    self.scale,
                    resolve.name(),
                    resolve.taps(),
                ),
            );
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (ow, oh) = self.gpu.target;
        // `WgpuContext::resize` replaces the persistent target even when the
        // size is unchanged, so the booking is re-derived either way below.
        self.gpu.resize(width, height);
        if (ow, oh) != self.gpu.target {
            self.scroll_scratch = Self::create_scroll_scratch(
                &self.gpu.device,
                self.gpu.target.0,
                self.gpu.target.1,
            );
            // The scratch pairs with the document target: re-book the scratch.
            // The target itself is re-booked by `WgpuContext::resize`.
            self.gpu_bytes.scroll_scratch = Some(GpuAllocation::texture(texture_bytes(
                self.gpu.target.0,
                self.gpu.target.1,
                crate::formats::INTERMEDIATE,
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
                &self.pipes.effect_sampler,
            );
            self.clear_next = true;
            self.chunks.clear();
            self.layers.clear();
        }
        // Unchanged size: the scratch is kept as-is, and so is the target's
        // booking (the context recreates the texture, not its byte count).
    }
}
