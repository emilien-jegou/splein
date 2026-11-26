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
            sw: target.width,
            sh: target.height,
            origin: target.origin,
        }
    }
}
