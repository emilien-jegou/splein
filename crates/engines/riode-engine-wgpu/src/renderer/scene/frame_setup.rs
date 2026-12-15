// Responsibility: Decides what a frame repaints: its damage, its clear, and the base it starts from.

use super::super::scene_build;
use super::*;

/// What a frame repaints: the clear decision, last frame's stale root layers, and the damage the
/// chunk selection runs against.
pub(super) struct FrameSetup {
    pub(super) clear: bool,
    /// Device-space regions of last frame's root layers; erased and repainted.
    pub(super) stale: Vec<ResolvedRect>,
    /// Logical damage union used to select chunks.
    pub(super) repaint: DamageRegion,
}

impl WgpuRenderer {
    /// What one frame's encoding did, as one line: the pass and draw counts beside the timings the
    /// census takes at the places that do the work.
    ///
    /// The census has existed since the frosted-card baseline and had no reader outside the tests,
    /// so a frame whose encoding cost 9 ms could not say which of its 237 passes the millisecond
    /// belonged to. This is that reader, and the format is chosen for diffing: two lines, one per
    /// rung, name the pass kind that grew and the phase inside it.
    ///
    /// Print it with `RIODE_TRACE_FRAME=1`. Led by the pass split because a pass is the expensive
    /// unit — measured at ~41 µs against ~1.7 µs for a draw on `bench/material_density` — and the
    /// three kinds have different owners: a content pass is unavoidable, a composite pass is a quad
    /// and a policy, and a chain pass is scratch a fused group did not need.
    pub(super) fn trace_census(&self) {
        let Some(census) = self.last_encode else {
            return;
        };
        riode_core::runtime::frame_trace::event(
            "encode.census",
            format_args!(
                "passes={} layer_passes={} composite_passes={} pyramid_passes={} culled_layers={} \
                 draws={} triangles={} merged={} texture_blocked={} instance_blocked={} culled={} \
                 materials={} bind_groups={} bind_group_hits={} target_rebuilds={} compositions={} \
                 replay_ops={} \
                 start_pass_ns={} layer_open_ns={} composite_ns={} chain_pass_ns={} targets_ns={} \
                 bind_groups_ns={} materials_ns={} effect_setup_ns={} effect_upload_ns={} \
                 effect_issue_ns={} copy_ns={} pyramid_ns={} compose_ns={} \
                 flush_ns={} finish_ns={} submit_ns={}",
                census.passes,
                census.layer_passes,
                census.composite_passes,
                census.pyramid_passes,
                census.culled_layers,
                census.draws,
                census.triangles,
                census.merged,
                census.texture_blocked,
                census.instance_blocked,
                census.culled,
                census.materials,
                census.bind_groups,
                census.bind_group_hits,
                census.target_rebuilds,
                census.compositions,
                census.replay_ops,
                census.start_pass_ns,
                census.layer_open_ns,
                census.composite_ns,
                census.chain_pass_ns,
                census.targets_ns,
                census.bind_groups_ns,
                census.materials_ns,
                census.effect_setup_ns,
                census.effect_upload_ns,
                census.effect_issue_ns,
                census.copy_ns,
                census.pyramid_ns,
                census.compose_ns,
                census.flush_ns,
                census.finish_ns,
                census.submit_ns,
            ),
        );
    }

    /// The frame graph, once a plan exists. Gated on the trace being on: `graph::dump` walks the
    /// whole resource list, which is not something a shipping frame should pay for.
    pub(super) fn trace_plan(&self, plan: &super::super::graph::FramePlan) {
        if !riode_core::runtime::frame_trace::enabled() {
            return;
        }
        riode_core::runtime::frame_trace::event(
            "plan.graph",
            format_args!("{}", super::super::graph::dump(plan)),
        );
    }

    /// What the frame's coverage audit found, as one line: the two shares R1 is about, and the first
    /// place a read outran its paint.
    pub(super) fn trace_coverage(&self) {
        if !riode_core::runtime::frame_trace::enabled() {
            return;
        }
        riode_core::runtime::frame_trace::event(
            "raster.coverage",
            format_args!(
                "intermediate_uncovered={:.1} frame_uncovered={:.1} first_defect={:?}",
                self.last_coverage.intermediate_px,
                self.last_coverage.frame_px,
                self.last_coverage.first_defect,
            ),
        );
    }

    pub(super) fn begin_frame(
        &mut self,
        scene: &Scene,
        damage: &DamageRegion,
        base_color: Color,
    ) -> FrameSetup {
        // Reference mode repaints everything: a probe comparing two schedules should not also be
        // comparing two damage plans. Taken here because it is the same decision as the clear, and
        // read from this renderer's arm rather than a process-wide switch.
        let full;
        let damage = if self.reference {
            full = {
                let mut full = DamageRegion::new();
                full.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(self.gpu.target.0.max(1) as f32)
                        .height(self.gpu.target.1.max(1) as f32)
                        .build(),
                );
                full
            };
            &full
        } else {
            damage
        };
        let clear = if self.reference {
            // Every frame starts from a known value: a reference arm that loaded would be
            // reporting on the previous frame's pixels.
            self.clear_next = false;
            true
        } else if self.clear_next {
            self.clear_next = false;
            true
        } else {
            damage.is_empty() || self.gpu.options().full_clear
        };
        riode_core::runtime::frame_trace::event(
            "raster.begin",
            format_args!(
                "clear={clear} scale={:.3} damage={:?} scene_chunks={}",
                self.scale,
                damage.rects(),
                scene.len(),
            ),
        );

        let stale = std::mem::take(&mut self.layers.stale_root_layers);
        self.buffers
            .reset_material_cursors(self.gpu.target.0, self.gpu.target.1);
        // Before anything emits: a repack owed by the last frame moves every surviving cell,
        // so it has to land before this frame bakes its first UV.
        self.atlas.next_frame(&self.gpu.queue);
        self.layers.next_frame();
        self.chunks.next_frame();
        self.images.next_frame();
        self.batch.set_scale(self.scale);
        // The factor every conversion below shares: `set_scale` clamps it, so a rect divided by one
        // number and multiplied by another comes back the wrong size. The base fill out of a
        // `density 4 × render_scale 2` frame covered twice the rect it was repainting, because the
        // divide used `self.scale` and the multiply did not.
        let scale = self.batch.scale();
        self.batch
            .set_viewport(self.gpu.target.0, self.gpu.target.1);
        self.batch.reset();

        // One repaint set, closed before anything reads it. The stale root layers belong in it
        // *before* the widening step: a chunk that a layer was freshly painted into is replayed
        // unclipped over its whole bounds, and `expand_unclipped_rebuilds` is what makes the
        // fill cover that same box. Folding the stale rects in afterwards left the erase set a
        // strict subset of the reuse set, so the band between a layer's region and its chunk's
        // bounds was composited over pixels that were never erased -- the layer blended into
        // its own previous frame, frame after frame, which is what "the card lost its glass"
        // looks like.
        let mut repaint = DamageRegion::new();
        for rect in damage.rects() {
            repaint.push(*rect);
        }
        for region in &stale {
            repaint.push(
                ResolvedRect::builder()
                    .x(region.x / scale)
                    .y(region.y / scale)
                    .width(region.width / scale)
                    .height(region.height / scale)
                    .build(),
            );
        }
        scene_build::expand_unclipped_rebuilds(scene, &mut repaint);

        if !clear {
            self.batch.emit_damage_base(&repaint, scale, base_color);
            // The stale regions again, in device px: the logical round-trip above can round an
            // edge, and a rim of one pixel that the chunk loop then repaints over is cheaper
            // than a rim it does not.
            for region in &stale {
                self.batch.emit_base_rect_dev(region, base_color);
            }
        }

        FrameSetup {
            clear,
            stale,
            repaint,
        }
    }
}
