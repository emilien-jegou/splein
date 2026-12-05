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
    /// The frame graph, once a plan exists. Gated on the trace being on: `graph::dump` walks the
    /// whole resource list, which is not something a shipping frame should pay for.
    pub(super) fn trace_plan(&self, plan: &super::super::graph::FramePlan) {
        if !riode::runtime::frame_trace::enabled() {
            return;
        }
        riode::runtime::frame_trace::event(
            "plan.graph",
            format_args!("{}", super::super::graph::dump(plan)),
        );
    }

    /// What the frame's coverage audit found, as one line: the two shares R1 is about, and the first
    /// place a read outran its paint.
    pub(super) fn trace_coverage(&self) {
        if !riode::runtime::frame_trace::enabled() {
            return;
        }
        riode::runtime::frame_trace::event(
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
                full.push(ResolvedRect::new(
                    0.0,
                    0.0,
                    self.gpu.target.0.max(1) as f32,
                    self.gpu.target.1.max(1) as f32,
                ));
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
            damage.is_empty() || temp_full_clear()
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
        scene_build::expand_unclipped_rebuilds(scene, &mut repaint);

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

}

/// Whether the frame forces a full clear, read once per process.
///
/// This sat inline in the clear decision, so it allocated a `String` from the
/// environment on every frame to answer a debug question that cannot change.
fn temp_full_clear() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| std::env::var_os("RIODE_TEMP_FULL_CLEAR").is_some())
}
