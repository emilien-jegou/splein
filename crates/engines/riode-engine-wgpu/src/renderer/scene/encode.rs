// Responsibility: The frame's one submission — the scene pass, the damage tint, the swapchain blit,
// and the decision to drop it all when a pipeline it draws is still compiling.

use super::super::imports::*;
use super::*;

impl WgpuRenderer {
    /// Encodes the scene pass (and optional swapchain blit), then submits.
    /// Emits the frame's execution plan to the trace, when a trace is being kept.
    ///
    /// One line per frame: nodes are draws, passes are authored work, `transient_bytes` is what
    /// the plan declared. Two of these diffed are how a scheduling change is noticed without
    /// looking at a single pixel.
    ///
    /// `surface` is the swapchain this frame paints into, and it is used at exactly one point: after
    /// the frame has decided it has something to show. Acquiring earlier would mean taking an image
    /// on a frame that ends up deferred, and a taken image that is never presented is never given
    /// back — the presentation engine keeps it, and enough of those leave the next acquire waiting
    /// out wgpu's one-second timeout with nothing wrong on the GPU at all.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_scene(
        &mut self,
        base_color: Color,
        clear: bool,
        surface: Option<&wgpu::Surface<'static>>,
        measure: bool,
        damage: &DamageRegion,
        repaint: &DamageRegion,
    ) -> Result<Encoded, BackendError> {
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
        let mut plan = crate::renderer::graph::FramePlan::new(
            self.gpu.target.0.max(1),
            self.gpu.target.1.max(1),
        );
        plan.set_recording(self.plan_recording);
        plan.set_fusion(self.fusion());
        let mut capture_share = crate::renderer::scene_pass::CaptureShare::new();
        // What landed on the compile thread since last frame, and whether this frame may hand a miss
        // to it: only a frame with somewhere to leave the previous pixels can.
        // A pipeline that landed from the thread is in the cache: the next frame that can write has
        // to know, because this frame may be the one that defers and never reaches the submit.
        if self.materials.collect_compiled() {
            self.gpu.pipeline_cache.mark_compiled();
        }
        self.materials
            .set_may_defer(surface.is_some() && self.gpu.options().defer_materials);
        // What the frame *writes*, as every retention reads it: the erase, and the clips a scroll
        // shift moved. A shift is a write with no rect — the blit moves every pixel inside its clip
        // — so a cache that only read `rects()` saw an untouched backdrop under a moved one (II.5.3).
        //
        // The erase, not the damage. `repaint` is what the frame erases and paints: the incoming
        // damage *plus* last frame's stale root-layer regions and the regions
        // `expand_unclipped_rebuilds` widens so a rebuilt chunk covers its whole bounds. Handing a
        // cache the smaller set let it answer "nothing touched your region" about pixels this very
        // frame wiped — a retained composite restored over a box that had just been repainted with
        // other content, and a capture joined across the wipe. Both of those are pixels from an
        // older frame that no later frame heals: an idle page keeps them until something changes
        // the layer's content (a hover), which is what a card "flashing in" under the pointer is.
        // Both sets are in **device** pixels, because that is the space of everything they are
        // compared against: a retained composite's region and capture come from the ops, and the
        // capture ledger takes its rects from ops and scissors — all device. The engine's damage
        // arrives in logical px, so passing it straight through compared two different rulers: at a
        // scale of 1 the two coincide, and at 2 (or the 1.28 a window reports) the logical rect is
        // `scale` times smaller than the region it should have been tested against, so a write that
        // does land on a card is judged not to and the card keeps last frame's pixels.
        let scale = self.scale;
        let device = |rect: &ResolvedRect| {
            ResolvedRect::builder()
                .x(rect.x * scale)
                .y(rect.y * scale)
                .width(rect.width * scale)
                .height(rect.height * scale)
                .build()
        };
        // What *changed*: the retained composite's question. A widened repaint redraws the same
        // content, so it does not invalidate a composite — only a region whose content moved does.
        let writes: Vec<ResolvedRect> = damage
            .rects()
            .iter()
            .map(device)
            .chain(
                damage
                    .scroll_shifts()
                    .iter()
                    .map(|shift| device(&shift.clip)),
            )
            .collect();
        // What *moved*: the shift clips on their own, because admission asks a different question
        // from invalidation. `writes` merges them with the damage, and refusing to retain a
        // composite whose region a *damage* rect touched would stop it being retained after any
        // legitimate change — the cache never working at all. A shift is different: the clip is in
        // `writes` every frame it happens, so the composite cannot be shown again until it moves
        // out, and storing it pays the copy for a hit that cannot come.
        let moved: Vec<ResolvedRect> = damage
            .scroll_shifts()
            .iter()
            .map(|shift| device(&shift.clip))
            .collect();
        // What was *wiped*: the base fill paints `repaint` in the base colour before any chunk
        // does, so every texel of it is written this frame whether or not its content changed. The
        // capture ledger has to know that, or a card joins a snapshot taken before the wipe and
        // samples the erase.
        let erased: Vec<ResolvedRect> = if clear {
            // A clear frame's erase is the whole target.
            vec![ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(self.gpu.target.0 as f32)
                .height(self.gpu.target.1 as f32)
                .build()]
        } else {
            repaint
                .rects()
                .iter()
                .map(device)
                .chain(
                    damage
                        .scroll_shifts()
                        .iter()
                        .map(|shift| device(&shift.clip)),
                )
                .collect()
        };
        ScenePassExecutor {
            gpu: &self.gpu,
            pipes: &self.pipes,
            batch: &self.batch,
            buffers: &self.buffers,
            layers: &mut self.layers,
            materials: &mut self.materials,
            atlas: &self.atlas,
            scale: self.scale,
            density: self.density,
            reference: self.reference,
            sw: self.gpu.target.0.max(1),
            sh: self.gpu.target.1.max(1),
            plan: &mut plan,
            record: self.plan_recording,
            capture: &mut capture_share,
            capture_plan: Default::default(),
            writes: &writes,
            erased: &erased,
            moved: &moved,
            rebuilt: Vec::new(),
            culled_layers: 0,
        }
        .execute(&mut enc, load_op);
        // Read after the pass, because this is when a frame knows it compiled a pipeline itself
        // rather than handing it over: the miss happens inside `execute`. Marked before the
        // deferral return, since a frame that drops its work still compiled it.
        if self.materials.take_inline_compiles() {
            self.gpu.pipeline_cache.mark_compiled_inline();
        }
        if self.materials.take_deferred() {
            // A pipeline this frame draws is still compiling. Nothing below runs and nothing is
            // submitted, so the frame is dropped whole rather than presented half-painted.
            riode_core::runtime::frame_trace::event(
                "encode.deferred",
                format_args!("reason=material compiling={}", self.materials.compiling()),
            );
            return Ok(Encoded::Deferred);
        }
        if let Some((start, count)) = self.damage_tint.take() {
            self.encode_damage_tint(&mut enc, start, count);
        }
        self.trace_plan(&plan);
        self.last_census = self.plan_recording.then(|| plan.census().into());

        // The frame has something to show, so it is now allowed to take an image — and it takes
        // one here, after every reason to drop the frame has been settled. A deferred frame leaves
        // without one, which is what keeps the swapchain from being starved by frames nobody saw.
        let target = match surface {
            Some(surface) => {
                let acquire_started = std::time::Instant::now();
                let frame = super::super::presenting::acquire_image(
                    surface,
                    &self.gpu.device,
                    &self.gpu.config,
                )?;
                self.acquire_cpu_ns = Some(counts::nanos(acquire_started.elapsed().as_nanos()));
                // After a successful acquire and before the blit: the retained pixels a scroll
                // moved have to travel with an image that will actually be shown, or the next
                // frame moves them a second time.
                self.apply_scroll_shifts(damage.scroll_shifts());
                Some(frame)
            }
            None => None,
        };
        if let Some(frame) = &target {
            let view_started = std::time::Instant::now();
            let target_view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            self.view_cpu_ns = Some(counts::nanos(view_started.elapsed().as_nanos()));
            let view = &target_view;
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
        let submit_started = std::time::Instant::now();
        self.gpu.queue.submit(Some(finished));
        // The submission half of `encode_submit_cpu_ns`, recorded on every frame rather than only
        // when the census is on: a driver that stalls the submit is the case that number could not
        // tell apart from our own encoding.
        self.submit_cpu_ns = Some(crate::counts::nanos(
            submit_started.elapsed().as_nanos(),
        ));
        encode_census::record(started, encode_census::submit_sink);
        Ok(Encoded::Submitted {
            ns: encode_submit_started.map(|started| counts::nanos(started.elapsed().as_nanos())),
            target,
        })
    }
}
