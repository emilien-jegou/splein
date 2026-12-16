use tracing::instrument;

#[path = "scene/encode.rs"]
mod encode;
#[path = "scene/encoded.rs"]
mod encoded;
#[path = "scene/frame_setup.rs"]
mod frame_setup;
#[path = "scene/overlay.rs"]
mod overlay;
#[path = "scene/ring_capacity.rs"]
mod ring_capacity;

use super::imports::*;
use super::scene_build::RasterOptions;
use super::WgpuRenderer;
use encoded::Encoded;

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
    ) -> Result<riode_core::runtime::RendererCounters, BackendError> {
        self.render_scene_offscreen_inner(scene, base_color, damage, None)
            .and_then(|painted| {
                // An offscreen render never defers (`may_defer` is false without a surface): it
                // has no previous frame to leave on screen and its caller asked for pixels.
                painted.map(|painted| painted.counters).ok_or_else(|| {
                    BackendError::raster("offscreen frame deferred a material compile")
                })
            })
    }

    /// Renders one frame into the persistent target, and into the swapchain when there is one.
    ///
    /// `surface` is the window this frame will present into, and passing it is what makes the frame
    /// allowed to defer — a miss may only be handed to the compile thread when there is somewhere to
    /// leave the previous pixels. The image itself is acquired *after* the deferral is known, so a
    /// frame that never paints never takes one: the presentation engine does not take a dropped image
    /// back, and a run of deferred frames that each took one would starve the swapchain and block the
    /// next present for wgpu's full one-second acquire timeout.
    ///
    /// `None` means nothing was submitted because a pipeline is still compiling.
    pub(super) fn render_scene_offscreen_inner(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
        surface: Option<&wgpu::Surface<'static>>,
    ) -> Result<Option<PaintedFrame>, BackendError> {
        let _raster_batch_probe =
            riode_core::runtime::semantic_probe(riode_core::runtime::Marker::RasterBatch);
        // Measured unconditionally, like `acquire_cpu_ns`: two `Instant::now` calls a frame against
        // the one span nothing named. It contains `scene_build_ns` and `upload_cpu_ns`, so it is a
        // ceiling for them rather than a sibling — a report subtracts, it does not sum.
        let pre_encode_started = std::time::Instant::now();
        let cache_hits_before = self.chunks.hits;
        let cache_misses_before = self.chunks.misses;

        // Before any pass is encoded: close out the bookkeeping of the previous frame and ask for
        // the spans it left in flight. The poll inside is non-blocking by construction.
        self.gpu.timing.begin(&self.gpu.device);
        let setup = self.begin_frame(scene, damage, base_color);
        let measure_renderer_timing = riode_core::runtime::renderer_timing_enabled();
        let mut coverage = FrameCoverage::new(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(self.gpu.target.0 as f32 / self.scale)
                .height(self.gpu.target.1 as f32 / self.scale)
                .build(),
        );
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
        // Measured every frame, like `acquire_cpu_ns` and `pre_encode_cpu_ns`: two `Instant::now`
        // against a span that is 1.45 ms of a 4.8 ms frame at 2 048 boxes. It was trace-gated while
        // the question was "how much of `frame.raster_ns` is this"; now that the answer is "most of
        // what is left", the number is a metric a batching change is judged on.
        let plan_started = std::time::Instant::now();
        let plan = self.batch.plan();
        self.plan_cpu_ns = Some(counts::nanos(plan_started.elapsed().as_nanos()));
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
        encode_census::blocked(plan.texture_blocked, plan.instance_blocked);
        riode_core::runtime::frame_trace::event(
            "raster.plan",
            format_args!(
                "draws_before={} draws_after={} merged={} texture_blocked={} instance_blocked={} plan_ns={}",
                plan.draws_before,
                plan.draws_after,
                plan.merged,
                plan.texture_blocked,
                plan.instance_blocked,
                self.plan_cpu_ns.unwrap_or(0),
            ),
        );
        let (upload_bytes, upload_cpu_ns) = self.flush_uploads(measure_renderer_timing);
        self.pre_encode_cpu_ns = Some(crate::counts::nanos(
            pre_encode_started.elapsed().as_nanos(),
        ));
        let (encode_submit_cpu_ns, target) = match self.encode_scene(
            base_color,
            setup.clear,
            surface,
            measure_renderer_timing,
            damage,
            &setup.repaint,
        )? {
            Encoded::Submitted { ns, target } => (ns, target),
            Encoded::Deferred => {
                // Nothing was submitted, so nothing this frame "drew" may be reused. The
                // executor has already run by the time the deferral is known: it stamped the
                // layer-content cache, recorded retained composites and wrote the stale root
                // layers, all for passes that left with the encoder. Serving those next frame
                // restores pixels no frame ever wrote -- a card with its border and its text and
                // none of its glass, for as long as the entry lives. Forgetting them costs one
                // full repaint on a frame the screen never showed, which `defer_present` already
                // re-banks as damage across the whole viewport.
                self.layers.clear();
                self.chunks.clear();
                return Ok(None);
            }
        };
        self.last_encode = encode_census::enabled().then(encode_census::take);
        self.trace_census();
        // After the submit, never before: a pipeline compiled in this frame is only in the cache
        // once the frame that needed it has been encoded. Cheap when nothing was compiled.
        //
        // Here as well as on the present path, because this is the only write a caller that drives
        // the device without a surface ever reaches — an offscreen render has no present frame, and
        // a probe that reads the file back after one frame is asking for exactly this write.
        self.gpu.pipeline_cache.flush();

        riode_core::runtime::frame_trace::event(
            "raster.end",
            format_args!(
                "ops={} rect_vertices={} glyph_vertices={} image_vertices={} upload_bytes={} chunk_cache_hits={} chunk_cache_misses={} retained_chunk_bytes={} captures_copied={} capture_joins={}",
                self.batch.ops.len(),
                self.batch.rect_verts.len(),
                self.batch.glyph_verts.len(),
                self.batch.image_verts.len(),
                upload_bytes,
                self.chunks.hits - cache_hits_before,
                self.chunks.misses - cache_misses_before,
                // What the cache is holding, in bytes: the budget A17 substituted for a count of
                // entries, printed where the hits it is paid for are printed (II.17).
                self.chunks.retained_bytes(),
                // The pool's two halves, side by side: a snapshot copied and a snapshot joined.
                // Pooled reuse is only worth anything if the second number is real (II.2.3).
                self.last_encode.map_or(0, |census| census.copies),
                self.last_encode.map_or(0, |census| census.capture_joins),
            ),
        );
        Ok(Some(PaintedFrame {
            counters: self.frame_counters(FrameCosts {
                scene_build_ns,
                upload_cpu_ns,
                encode_submit_cpu_ns,
                upload_bytes,
                chunk_hits: self.chunks.hits - cache_hits_before,
                chunk_misses: self.chunks.misses - cache_misses_before,
            }),
            target,
        }))
    }

    /// The counters a finished frame reports, from what it cost and what it left behind.
    ///
    /// One struct of costs in, one `RendererCounters` out: the frame builder is a sequence of phases
    /// and this is the accounting after them, so keeping the two apart is what stops a new counter
    /// from being a new line in a hundred-line function.
    fn frame_counters(&mut self, costs: FrameCosts) -> riode_core::runtime::RendererCounters {
        let census = self.last_encode;
        riode_core::runtime::RendererCounters {
            scene_build_ns: costs.scene_build_ns,
            upload_cpu_ns: costs.upload_cpu_ns,
            encode_submit_cpu_ns: costs.encode_submit_cpu_ns,
            submit_cpu_ns: self.submit_cpu_ns,
            acquire_cpu_ns: self.acquire_cpu_ns,
            pre_encode_cpu_ns: self.pre_encode_cpu_ns,
            plan_cpu_ns: self.plan_cpu_ns,
            view_cpu_ns: self.view_cpu_ns,
            present_call_cpu_ns: self.present_call_cpu_ns,
            uploaded_bytes: Some(costs.upload_bytes as u64),
            chunk_cache_hits: Some(costs.chunk_hits),
            chunk_cache_misses: Some(costs.chunk_misses),
            draw_calls: census.map(|census| u64::from(census.draws)),
            merged_draws: census.map(|census| u64::from(census.merged)),
            texture_blocked_draws: census.map(|census| u64::from(census.texture_blocked)),
            instance_blocked_draws: census.map(|census| u64::from(census.instance_blocked)),
            culled_draws: census.map(|census| u64::from(census.culled)),
            replayed_ops: census.map(|census| u64::from(census.replay_ops)),
            replayed_vertices: census.map(|census| u64::from(census.replay_vertices)),
            passes: census.map(|census| u64::from(census.passes)),
            triangles: census.map(|census| u64::from(census.triangles)),
            compositions: census.map(|census| u64::from(census.compositions)),
            compose_cpu_ns: census.map(|census| census.compose_ns),
            scene_ops: Some(self.batch.ops.len() as u64),
            rect_vertices: Some(self.batch.rect_verts.len() as u64),
            glyph_vertices: Some(self.batch.glyph_verts.len() as u64),
            image_vertices: Some(self.batch.image_verts.len() as u64),
            images_uploaded: Some(self.images.uploads()),
            gpu_bytes: Some(self.gpu.meter().bytes()),
            // A frame late by construction: a timestamp pair can only be read after the GPU ran the
            // pass that wrote it, and waiting for that in the same frame is the stall this exists
            // to avoid. `gpu_ns_frame` says which frame the numbers describe.
            gpu_ns: self.gpu.timing.last().map(|(_, times)| times),
            gpu_ns_frame: self.gpu.timing.last().map(|(frame, _)| frame),
            glyph: Some(self.glyph_frame()),
        }
    }

    /// Decides clear vs damage, resets per-frame caches, and emits base quads.
    /// Resolves atlas uploads and copies staged vertices to the GPU.
    fn flush_uploads(&mut self, measure: bool) -> (usize, Option<u64>) {
        // Resolve the frame's batched atlas uploads before anything submits:
        // every dirty glyph cell reaches the GPU in one write_texture.
        let _gpu_upload_probe =
            riode_core::runtime::semantic_probe(riode_core::runtime::Marker::GpuUpload);
        let upload_started = measure.then(std::time::Instant::now);
        self.atlas.flush(&self.gpu.queue);
        let upload_bytes = self.upload_vertex_buffers();
        drop(_gpu_upload_probe);
        let upload_cpu_ns =
            upload_started.map(|started| counts::nanos(started.elapsed().as_nanos()));
        (upload_bytes, upload_cpu_ns)
    }
}

#[cfg(test)]
#[path = "scene/tests.rs"]
mod tests;

/// A frame that reached the GPU: what it cost, and the swapchain image it is waiting to be shown in.
///
/// The image travels with the counters because it is acquired only once the frame knows it has
/// something to show, which is *after* the renderer has finished deciding. The caller that handed in
/// the surface is the caller that presents it, so nothing in the renderer holds a swapchain image.
pub(super) struct PaintedFrame {
    pub counters: riode_core::runtime::RendererCounters,
    pub target: Option<wgpu::SurfaceTexture>,
}

/// What one frame cost, gathered by the frame builder and reported by [`WgpuRenderer::frame_counters`].
struct FrameCosts {
    scene_build_ns: Option<u64>,
    upload_cpu_ns: Option<u64>,
    encode_submit_cpu_ns: Option<u64>,
    upload_bytes: usize,
    chunk_hits: u64,
    chunk_misses: u64,
}
