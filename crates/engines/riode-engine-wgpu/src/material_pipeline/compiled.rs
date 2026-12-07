// Responsibility: What a material pipeline is while it is not yet the renderer's: the identity the
// cache files it under, and the handle bundle a compile thread hands back.

/// Which of the two pipeline families a slot belongs to.
///
/// The two are keyed differently — a material pipeline's blend arm is part of its key, an effect's is
/// part of its signature — so one map holding both cannot be keyed by signature alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PipelineKind {
    Material,
    Effect,
}

/// One compiled pipeline's identity: what the cache asks for, and what is in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PipelineKey {
    pub kind: PipelineKind,
    /// The composition signature, as the cache computed it.
    pub signature: u64,
    /// The material's `replace` arm. Always `false` for an effect, whose blend is in the signature.
    pub replace: bool,
}

impl PipelineKey {
    /// The key of one material pipeline.
    pub(crate) fn material(signature: u64, replace: bool) -> Self {
        Self {
            kind: PipelineKind::Material,
            signature,
            replace,
        }
    }

    /// The key of one effect pipeline.
    pub(crate) fn effect(signature: u64) -> Self {
        Self {
            kind: PipelineKind::Effect,
            signature,
            replace: false,
        }
    }
}

/// One material pipeline, built for the device but bound to nobody's buffers yet.
///
/// This is what the compile thread can produce and the draw threads cannot: a pipeline and the
/// layouts its bind groups must be built against are a pure function of the device and the composed
/// WGSL. The bind groups themselves pin the renderer's ring buffers, so they are stitched in
/// afterwards, on the thread that owns those buffers (`create_material_pipeline`).
pub(crate) struct CompiledMaterial {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_layout: wgpu::BindGroupLayout,
    pub uniform_layout: Option<wgpu::BindGroupLayout>,
    pub capture_layout: Option<wgpu::BindGroupLayout>,
    pub accumulated_layout: Option<wgpu::BindGroupLayout>,
}

/// One effect pipeline, in the same state and for the same reason.
pub(crate) struct CompiledEffect {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_layout: wgpu::BindGroupLayout,
    pub tex_layout: wgpu::BindGroupLayout,
    pub accumulated_layout: Option<wgpu::BindGroupLayout>,
}

/// A pipeline as it arrives from the compile thread, with the key that says where it belongs.
pub(crate) enum Compiled {
    Material(PipelineKey, CompiledMaterial),
    Effect(PipelineKey, CompiledEffect),
}

impl Compiled {
    /// The key this pipeline is filed under.
    pub(crate) fn key(&self) -> PipelineKey {
        match self {
            Self::Material(key, _) | Self::Effect(key, _) => *key,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_and_an_effect_of_one_signature_are_different_slots() {
        // Both families come from the same composition hasher, so an in-flight or ready map keyed by
        // the signature alone would hand one family's pipeline to the other's draw.
        assert_ne!(PipelineKey::material(0x1234, false), PipelineKey::effect(0x1234));
    }

    #[test]
    fn the_two_blend_arms_of_one_material_are_different_slots() {
        assert_ne!(
            PipelineKey::material(0x1234, false),
            PipelineKey::material(0x1234, true)
        );
    }
}
