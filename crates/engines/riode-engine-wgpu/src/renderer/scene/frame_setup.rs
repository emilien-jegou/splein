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
    pub(super) fn begin_frame(
        &mut self,
        scene: &Scene,
        damage: &DamageRegion,
        base_color: Color,
    ) -> FrameSetup {
        // Reference mode repaints everything: a probe comparing two schedules should not also be
        // comparing two damage plans. Taken here because it is the same decision as the clear.
        let full;
        let damage = if crate::context::reference_mode() {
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
        let clear = if crate::context::reference_mode() {
            // Every frame starts from a known value: a reference arm that loaded would be
            // reporting on the previous frame's pixels.
            self.clear_next = false;
            true
        } else if self.clear_next {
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
        scene_build::expand_sampling_dependencies(scene, &mut repaint);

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
        self.last_repaint = repaint.rects().to_vec();
        FrameSetup {
            clear,
            stale,
            repaint,
        }
    }

}
