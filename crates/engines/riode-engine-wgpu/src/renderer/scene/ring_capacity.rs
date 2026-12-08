// Responsibility: Sizes the material uniform rings for one frame's draws, before encoding.

use super::super::WgpuRenderer;

impl WgpuRenderer {
    /// Sizes the material uniform rings for this frame's draws, before anything is encoded.
    ///
    /// The rings hold one 256-byte `ElementGeo` slot per material draw and one aligned slot
    /// per fusion group's uniforms. They used to be a fixed 64 KiB with no growth path:
    /// `alloc_*_offset` answered `None` past 256 slots and the draw paths read that as "skip
    /// this draw", so any frame with more than 256 material draws silently lost the rest --
    /// a 640-quad page dropped its frosted panel entirely, with one `warn!` nobody sees and
    /// no error. The rings can only be replaced between the plan and the encode, because
    /// every cached material/effect bind group pins the buffer objects; replacing them
    /// therefore drops those cache entries, which is what `ensure_material_cap` reports.
    pub(super) fn reserve_material_rings(&mut self) {
        let mut slots = 0u64;
        let mut bytes = 0u64;
        let fusion = self.fusion();
        for op in &self.batch.ops {
            let (paint, phase) = match op {
                crate::command::Op::SurfaceDirect { paint, .. } => {
                    (paint, riode_render_contract::GroupPhase::Surface)
                }
                crate::command::Op::Chain { paint, .. } => {
                    (paint, riode_render_contract::GroupPhase::Overlay)
                }
                _ => continue,
            };
            slots += 1;
            for group in 0..riode_render_contract::group_count(paint, phase, fusion) {
                let (_, composed) = self.materials.compose(paint, phase, group, fusion);
                bytes += (composed.total_uniform_size.max(16) as u64).div_ceil(256) * 256;
            }
        }
        if self
            .buffers
            .ensure_material_cap(&self.gpu.device, slots, bytes)
        {
            self.materials.forget_dynamic_bind_groups();
        }
    }
}
