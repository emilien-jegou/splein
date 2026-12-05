use tracing::instrument;

#[path = "scene/frame_setup.rs"]
mod frame_setup;
#[path = "scene/overlay.rs"]
mod overlay;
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

    /// Renders a scene offscreen and returns the frame's counters.
    ///
    /// The public entry point drops them, because a probe that only wants pixels should not carry a
    /// struct around. A baseline that measures the CPU path needs them, and re-deriving them from the
    /// frame trace is not the same measurement.
    pub fn render_scene_offscreen_counted(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<riode::runtime::RendererCounters, BackendError> {
        self.render_scene_offscreen_inner(scene, base_color, damage, None)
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

        // Before any pass is encoded: close out the bookkeeping of the previous frame and ask for
        // the spans it left in flight. The poll inside is non-blocking by construction.
        self.gpu.timing.begin(&self.gpu.device);
        let setup = self.begin_frame(scene, damage, base_color);
        let measure_renderer_timing = riode::runtime::renderer_timing_enabled();
        let mut coverage = FrameCoverage::new(ResolvedRect::new(
            0.0,
            0.0,
            self.gpu.target.0 as f32 / self.scale,
            self.gpu.target.1 as f32 / self.scale,
        ));
        let scene_build_ns = self.rasterize_chunks(
            scene,
            &setup.stale,
            RasterOptions {
                clear: setup.clear,
                repaint: &setup.repaint,
                measure_renderer_timing,
            },
            &mut coverage,
        );
        // What every pass needed, checked against what the frame wrote. This is R1 of the roadmap:
        // a partial frame is correct only if nothing read past the region painted into it.
        coverage.audit(scene);
        self.last_coverage = SourceCoverage {
            intermediate_px: coverage.intermediate_px,
            frame_px: coverage.frame_px,
            first_defect: coverage.first_defect,
        };
        let plan = self.batch.plan();
        // After the plan, not after the chunk loop: `plan` rebuilds the vertex arrays from the
        // ops that reference them, so a quad no op points at is discarded there. The overlay's
        // quads are exactly such a quad — they belong to the overlay pass, not to any op.
        self.damage_tint = self
            .damage_overlay
            .then(|| Self::push_damage_tint(&mut self.batch, damage.rects(), self.scale))
            .flatten();
        self.reserve_material_rings();
        self.trace_coverage();
        encode_census::merged(plan.merged);
        encode_census::texture_blocked(plan.texture_blocked);
        riode::runtime::frame_trace::event(
            "raster.plan",
            format_args!(
                "draws_before={} draws_after={} merged={} texture_blocked={}",
                plan.draws_before, plan.draws_after, plan.merged, plan.texture_blocked
            ),
        );
        let (upload_bytes, upload_cpu_ns) = self.flush_uploads(measure_renderer_timing);
        let encode_submit_cpu_ns = self.encode_scene(
            base_color,
            setup.clear,
            present_view,
            measure_renderer_timing,
            damage,
        );
        self.last_encode = encode_census::enabled().then(encode_census::take);
        // After the submit, never before: a pipeline compiled in this frame is only in the cache
        // once the frame that needed it has been encoded. Cheap when nothing was compiled.
        self.gpu.pipeline_cache.flush();

        riode::runtime::frame_trace::event(
            "raster.end",
            format_args!(
                "ops={} rect_vertices={} glyph_vertices={} image_vertices={} upload_bytes={} chunk_cache_hits={} chunk_cache_misses={} captures_copied={} capture_joins={}",
                self.batch.ops.len(),
                self.batch.rect_verts.len(),
                self.batch.glyph_verts.len(),
                self.batch.image_verts.len(),
                upload_bytes,
                self.chunks.hits - cache_hits_before,
                self.chunks.misses - cache_misses_before,
                // The pool's two halves, side by side: a snapshot copied and a snapshot joined.
                // Pooled reuse is only worth anything if the second number is real (II.2.3).
                self.last_encode.map_or(0, |census| census.copies),
                self.last_encode.map_or(0, |census| census.capture_joins),
            ),
        );
        Ok(riode::runtime::RendererCounters {
            scene_build_ns,
            upload_cpu_ns,
            encode_submit_cpu_ns,
            uploaded_bytes: Some(upload_bytes as u64),
            chunk_cache_hits: Some(self.chunks.hits - cache_hits_before),
            chunk_cache_misses: Some(self.chunks.misses - cache_misses_before),
            draw_calls: self.last_encode.map(|census| u64::from(census.draws)),
            merged_draws: self.last_encode.map(|census| u64::from(census.merged)),
            culled_draws: self.last_encode.map(|census| u64::from(census.culled)),
            passes: self.last_encode.map(|census| u64::from(census.passes)),
            compositions: self.last_encode.map(|census| u64::from(census.compositions)),
            compose_cpu_ns: self.last_encode.map(|census| census.compose_ns),
            scene_ops: Some(self.batch.ops.len() as u64),
            rect_vertices: Some(self.batch.rect_verts.len() as u64),
            glyph_vertices: Some(self.batch.glyph_verts.len() as u64),
            image_vertices: Some(self.batch.image_verts.len() as u64),
            gpu_bytes: Some(crate::report::process_gpu_bytes()),
            // A frame late by construction: a timestamp pair can only be read after the GPU ran the
            // pass that wrote it, and waiting for that in the same frame is the stall this exists
            // to avoid. `gpu_ns_frame` says which frame the numbers describe.
            gpu_ns: self.gpu.timing.last().map(|(_, times)| times),
            gpu_ns_frame: self.gpu.timing.last().map(|(frame, _)| frame),
        })
    }

    /// Decides clear vs damage, resets per-frame caches, and emits base quads.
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
    #[allow(clippy::too_many_arguments)]
    fn encode_scene(
        &mut self,
        base_color: Color,
        clear: bool,
        present_view: Option<&wgpu::TextureView>,
        measure: bool,
        damage: &DamageRegion,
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
        plan.set_recording(self.plan_recording);
        plan.set_fusion(self.fusion());
        let mut capture_share = crate::renderer::scene_pass::CaptureShare::new();
        // What the frame wrote, as the retains read it: the damage rects *and* the clips a scroll
        // shift moved. A shift is a write with no rect — the retained-pixel blit moves every pixel
        // inside its clip — so a cache that only read `rects()` saw an untouched backdrop under a
        // moved one (II.5.3).
        let writes: Vec<ResolvedRect> = damage
            .rects()
            .iter()
            .chain(damage.scroll_shifts().iter().map(|shift| &shift.clip))
            .copied()
            .collect();
        ScenePassExecutor {
            gpu: &self.gpu,
            pipes: &self.pipes,
            batch: &self.batch,
            buffers: &self.buffers,
            layers: &mut self.layers,
            materials: &mut self.materials,
            atlas: &self.atlas,
            scale: self.scale,
            reference: self.reference,
            sw: self.gpu.target.0.max(1),
            sh: self.gpu.target.1.max(1),
            plan: &mut plan,
            record: self.plan_recording,
            capture: &mut capture_share,
            capture_plan: Default::default(),
            damage: &writes,
            culled_layers: 0,
        }
        .execute(&mut enc, load_op);
        if let Some((start, count)) = self.damage_tint.take() {
            self.encode_damage_tint(&mut enc, start, count);
        }
        self.trace_plan(&plan);
        self.last_census = self.plan_recording.then(|| plan.census().into());

        if let Some(view) = present_view {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: self.gpu.timing.marks(GpuPhase::Blit),
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipes.blit_pipeline);
            pass.set_bind_group(0, &self.blit_bg, &[]);
            pass.draw(0..6, 0..1);
        }

        let started = encode_census::timer();
        self.buffers.flush_material(&self.gpu.queue);
        self.buffers.flush_layer_uniforms(&self.gpu.queue);
        encode_census::record(started, encode_census::flush_sink);
        // Every pass has ended by now: resolve the frame's timestamp pairs into the buffer the
        // next frame will map. After the finish, and the pairs would miss the submission.
        self.gpu.timing.end_frame(&mut enc);
        let started = encode_census::timer();
        let finished = enc.finish();
        encode_census::record(started, encode_census::finish_sink);
        let started = encode_census::timer();
        self.gpu.queue.submit(Some(finished));
        encode_census::record(started, encode_census::submit_sink);
        encode_submit_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64)
    }
}

#[cfg(test)]
#[path = "scene/tests.rs"]
mod tests;
