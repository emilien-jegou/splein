use tracing::instrument;

#[path = "scene/ring_capacity.rs"]
mod ring_capacity;

use super::imports::*;
use super::scene_build::RasterOptions;
use super::WgpuRenderer;

fn to_wgpu(c: Color) -> wgpu::Color {
    wgpu::Color {
        r: c.r as f64,
        g: c.g as f64,
        b: c.b as f64,
        a: c.a as f64,
    }
}

/// Clear color for the sRGB-tagged persistent target. wgpu passes clear
/// values raw to the backend, and Vulkan treats them as LINEAR on sRGB
/// formats ("clear value being treated as linear if the image is sRGB") —
/// so the author color converts here, once, like every other pipeline
/// input. Rendered damage repaints agree (BaseQuads carry linear vertex
/// colors).
fn to_wgpu_clear(c: Color) -> wgpu::Color {
    // The persistent target stores PREMULTIPLIED linear color (see the blit
    // shader), so the clear and the repaint base quads must premultiply too.
    let linear = c.to_linear();
    to_wgpu(Color {
        r: linear.r * linear.a,
        g: linear.g * linear.a,
        b: linear.b * linear.a,
        a: linear.a,
    })
}

/// Per-frame inputs derived from damage before any rasterization starts.
struct FrameSetup {
    clear: bool,
    /// Device-space regions of last frame's root layers; erased and repainted.
    stale: Vec<ResolvedRect>,
    /// Logical damage union used to select chunks.
    repaint: DamageRegion,
}

impl WgpuRenderer {
    #[instrument(skip_all, fields(clear = %self.clear_next, scale = %self.scale))]
    pub fn render_scene_offscreen(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<(), BackendError> {
        self.render_scene_offscreen_inner(scene, base_color, damage, None)
            .map(|_| ())
    }

    pub(super) fn render_scene_offscreen_inner(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
        present_view: Option<&wgpu::TextureView>,
    ) -> Result<riode::runtime::RendererCounters, BackendError> {
        let _raster_batch_probe =
            riode::runtime::semantic_probe(riode::runtime::Marker::RasterBatch);
        let cache_hits_before = self.chunks.hits;
        let cache_misses_before = self.chunks.misses;

        let setup = self.begin_frame(scene, damage, base_color);
        let measure_renderer_timing = riode::runtime::renderer_timing_enabled();
        let scene_build_ns = self.rasterize_chunks(
            scene,
            &setup.repaint,
            &setup.stale,
            RasterOptions {
                clear: setup.clear,
                repaint: &setup.repaint,
                measure_renderer_timing,
            },
        );
        let plan = self.batch.plan();
        self.reserve_material_rings();
        riode::runtime::frame_trace::event(
            "raster.plan",
            format_args!(
                "draws_before={} draws_after={} merged={}",
                plan.draws_before, plan.draws_after, plan.merged
            ),
        );
        let (upload_bytes, upload_cpu_ns) = self.flush_uploads(measure_renderer_timing);
        let encode_submit_cpu_ns = self.encode_scene(
            base_color,
            setup.clear,
            present_view,
            measure_renderer_timing,
        );

        riode::runtime::frame_trace::event(
            "raster.end",
            format_args!(
                "ops={} rect_vertices={} glyph_vertices={} image_vertices={} upload_bytes={} chunk_cache_hits={} chunk_cache_misses={}",
                self.batch.ops.len(),
                self.batch.rect_verts.len(),
                self.batch.glyph_verts.len(),
                self.batch.image_verts.len(),
                upload_bytes,
                self.chunks.hits - cache_hits_before,
                self.chunks.misses - cache_misses_before,
            ),
        );
        Ok(riode::runtime::RendererCounters {
            scene_build_ns,
            upload_cpu_ns,
            encode_submit_cpu_ns,
            uploaded_bytes: Some(upload_bytes as u64),
            chunk_cache_hits: Some(self.chunks.hits - cache_hits_before),
            chunk_cache_misses: Some(self.chunks.misses - cache_misses_before),
            scene_ops: Some(self.batch.ops.len() as u64),
            rect_vertices: Some(self.batch.rect_verts.len() as u64),
            glyph_vertices: Some(self.batch.glyph_verts.len() as u64),
            image_vertices: Some(self.batch.image_verts.len() as u64),
            gpu_bytes: Some(crate::report::process_gpu_bytes()),
        })
    }

    /// Decides clear vs damage, resets per-frame caches, and emits base quads.
    fn begin_frame(
        &mut self,
        scene: &Scene,
        damage: &DamageRegion,
        base_color: Color,
    ) -> FrameSetup {
        let clear = if self.clear_next {
            self.clear_next = false;
            true
        } else {
            damage.is_empty() || std::env::var("RIODE_TEMP_FULL_CLEAR").is_ok()
        };
        riode::runtime::frame_trace::event(
            "raster.begin",
            format_args!(
                "clear={clear} scale={:.3} damage={:?} scene_chunks={}",
                self.scale,
                damage.rects(),
                scene.chunks.len(),
            ),
        );

        let stale = std::mem::take(&mut self.layers.stale_root_layers);
        self.buffers
            .reset_material_cursors(self.gpu.target.0, self.gpu.target.1);
        self.atlas.next_frame();
        self.layers.next_frame();
        self.chunks.next_frame();
        self.images.next_frame();
        self.batch.set_scale(self.scale);
        self.batch
            .set_viewport(self.gpu.target.0, self.gpu.target.1);
        self.batch.reset();

        let mut repaint = DamageRegion::new();
        for rect in damage.rects() {
            repaint.push(*rect);
        }
        super::scene_build::expand_unclipped_rebuilds(scene, &mut repaint);

        if !clear {
            self.batch.emit_damage_base(&repaint, self.scale, base_color);
            for region in &stale {
                self.batch.emit_base_rect_dev(region, base_color);
            }
        }

        for rect in &stale {
            repaint.push(ResolvedRect::new(
                rect.x / self.scale,
                rect.y / self.scale,
                rect.width / self.scale,
                rect.height / self.scale,
            ));
        }
        FrameSetup {
            clear,
            stale,
            repaint,
        }
    }

    /// Resolves atlas uploads and copies staged vertices to the GPU.
    fn flush_uploads(&mut self, measure: bool) -> (usize, Option<u64>) {
        // Resolve the frame's batched atlas uploads before anything submits:
        // every dirty glyph cell reaches the GPU in one write_texture.
        let _gpu_upload_probe = riode::runtime::semantic_probe(riode::runtime::Marker::GpuUpload);
        let upload_started = measure.then(std::time::Instant::now);
        self.atlas.flush(&self.gpu.queue);
        let upload_bytes = self.upload_vertex_buffers();
        drop(_gpu_upload_probe);
        let upload_cpu_ns =
            upload_started.map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64);
        (upload_bytes, upload_cpu_ns)
    }

    /// Encodes the scene pass (and optional swapchain blit), then submits.
    /// Emits the frame's execution plan to the trace, when a trace is being kept.
    ///
    /// One line per frame: nodes are draws, passes are authored work, `transient_bytes` is what
    /// the plan declared. Two of these diffed are how a scheduling change is noticed without
    /// looking at a single pixel.
    fn trace_plan(&self, plan: &crate::renderer::graph::FramePlan) {
        if !riode::runtime::frame_trace::enabled() {
            return;
        }
        riode::runtime::frame_trace::event(
            "plan.graph",
            format_args!("{}", crate::renderer::graph::dump(plan)),
        );
    }

    fn encode_scene(
        &mut self,
        base_color: Color,
        clear: bool,
        present_view: Option<&wgpu::TextureView>,
        measure: bool,
    ) -> Option<u64> {
        let encode_submit_started = measure.then(std::time::Instant::now);
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-frame"),
            });
        let load_op = if clear {
            wgpu::LoadOp::Clear(to_wgpu_clear(base_color))
        } else {
            wgpu::LoadOp::Load
        };
        let mut plan = crate::renderer::graph::FramePlan::new(self.gpu.target.0.max(1), self.gpu.target.1.max(1));
        ScenePassExecutor {
            gpu: &self.gpu,
            pipes: &self.pipes,
            batch: &self.batch,
            buffers: &self.buffers,
            layers: &mut self.layers,
            materials: &mut self.materials,
            atlas: &self.atlas,
            scale: self.scale,
            sw: self.gpu.target.0.max(1),
            sh: self.gpu.target.1.max(1),
            plan: &mut plan,
            record: self.plan_recording,
        }
        .execute(&mut enc, load_op);
        self.trace_plan(&plan);
        self.last_census = self.plan_recording.then(|| plan.census().into());

        if let Some(view) = present_view {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipes.blit_pipeline);
            pass.set_bind_group(0, &self.blit_bg, &[]);
            pass.draw(0..6, 0..1);
        }

        self.buffers.flush_material(&self.gpu.queue);
        self.buffers.flush_layer_uniforms(&self.gpu.queue);
        self.gpu.queue.submit(Some(enc.finish()));
        encode_submit_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64)
    }
}

#[cfg(test)]
#[path = "scene/tests.rs"]
mod tests;
