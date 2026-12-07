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
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_scene(
        &mut self,
        base_color: Color,
        clear: bool,
        present_view: Option<&wgpu::TextureView>,
        measure: bool,
        damage: &DamageRegion,
    ) -> Encoded {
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
        // What landed on the compile thread since last frame, and whether this frame may hand a miss
        // to it: only a frame with somewhere to leave the previous pixels can.
        self.materials.collect_compiled();
        self.materials.set_may_defer(present_view.is_some());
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
        if self.materials.take_deferred() {
            // A pipeline this frame draws is still compiling. Nothing below runs and nothing is
            // submitted, so the frame is dropped whole rather than presented half-painted.
            riode::runtime::frame_trace::event("encode.deferred", format_args!("reason=material"));
            return Encoded::Deferred;
        }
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
        Encoded::Submitted(
            encode_submit_started.map(|started| counts::nanos(started.elapsed().as_nanos())),
        )
    }
}
