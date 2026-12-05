// Responsibility: Rebinds the material runner to a layer render target.

use super::*;

impl<'a> MaterialRunner<'a> {
    /// Rebinds this runner to a layer target's size and origin.
    pub(crate) fn for_target(&self, target: LayerTarget) -> MaterialRunner<'a> {
        MaterialRunner {
            gpu: self.gpu,
            buffers: self.buffers,
            effect_sampler: self.effect_sampler,
            scale: self.scale,
            // The paint pipeline's coordinate space is device px: the composed vertex stage
            // divides by this extent to reach clip space, so a target holding fewer texels than
            // device pixels normalises exactly like a 1:1 one (II.7.4).
            sw: target.device_width.round() as u32,
            sh: target.device_height.round() as u32,
            fusion: self.fusion,
            origin: target.origin,
        }
    }
}
