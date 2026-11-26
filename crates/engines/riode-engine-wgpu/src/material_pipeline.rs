// Responsibility: Caches compiled WGSL shaders, pipelines, and permanent dynamic uniform bind groups.

use riode::foundation::LayerPaint;
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type MaterialComposition = Arc<riode_primitives::ComposedMaterialShader>;
type EffectComposition = Arc<riode_primitives::ComposedEffectShader>;
const MAX_COMPOSITIONS_PER_KIND: usize = 256;

mod create;
use create::{create_effect_pipeline, create_material_pipeline};

fn remember_composition<V>(
    cache: &mut FxHashMap<u64, V>,
    count: &mut usize,
    signature: u64,
    composed: V,
) {
    if cache.insert(signature, composed).is_none() {
        *count += 1;
    }
    while *count > MAX_COMPOSITIONS_PER_KIND {
        let Some(key) = cache.keys().next().copied() else {
            break;
        };
        cache.remove(&key);
        *count -= 1;
    }
}

/// Composition phase: the ordered stage chain that shapes the generated WGSL.
#[derive(Clone, Copy, Hash)]
enum Phase {
    Material,
    Overlay,
}

fn hash_stage(stage: &dyn riode::foundation::Stage, hasher: &mut rustc_hash::FxHasher) {
    stage.uniform_size().hash(hasher);
    (stage.blend_mode() as u8).hash(hasher);
    stage.requires_backdrop().hash(hasher);
    stage.wgsl_source().hash(hasher);
}

/// Signature of the generated surface shader: stage code, layout sizes, and
/// blend/backdrop behavior. Paint *values* live in uniforms, so two bundles
/// with the same stage sequence share one composition and one pipeline.
fn composition_signature(paint: &LayerPaint, phase: Phase) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    phase.hash(&mut hasher);
    if let Some(shape) = paint.shape.as_ref() {
        shape.stages.len().hash(&mut hasher);
        for stage in shape.stages.iter() {
            hash_stage(stage.as_ref(), &mut hasher);
        }
    } else {
        0usize.hash(&mut hasher);
    }
    let stages = match phase {
        Phase::Material => paint.surface.as_ref().map(|material| &material.stages),
        Phase::Overlay => paint.after_children.as_ref().map(|overlay| &overlay.stages),
    };
    match stages {
        Some(stages) => {
            stages.len().hash(&mut hasher);
            for stage in stages.iter() {
                hash_stage(stage.as_ref(), &mut hasher);
            }
        }
        None => 0usize.hash(&mut hasher),
    }
    hasher.finish()
}

fn effect_signature(paint: &LayerPaint) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    0xEFu8.hash(&mut hasher);
    match paint.composite.as_ref() {
        Some(effect) => {
            (effect.composite_blend() as u8).hash(&mut hasher);
            effect.stages.len().hash(&mut hasher);
            for stage in effect.stages.iter() {
                stage.uniform_size().hash(&mut hasher);
                stage.blend_mode().map(|m| m as u8).hash(&mut hasher);
                stage.requires_backdrop().hash(&mut hasher);
                stage.wgsl_source().hash(&mut hasher);
            }
        }
        None => 0usize.hash(&mut hasher),
    }
    hasher.finish()
}

/// Inputs for creating or retrieving a material pipeline.
#[derive(Clone, Copy)]
pub(crate) struct MaterialPipelineSpec<'a> {
    pub device: &'a wgpu::Device,
    pub material_geo_buf: &'a wgpu::Buffer,
    pub material_uniform_buf: &'a wgpu::Buffer,
    /// Composition signature: the pipeline cache key.
    pub signature: u64,
    pub wgsl: &'a str,
    pub uniform_size: usize,
    pub target_format: wgpu::TextureFormat,
}

/// Inputs for creating or retrieving an effect pipeline.
#[derive(Clone, Copy)]
pub(crate) struct EffectPipelineSpec<'a> {
    pub device: &'a wgpu::Device,
    pub ortho_buf: &'a wgpu::Buffer,
    pub material_geo_buf: &'a wgpu::Buffer,
    /// Composition signature: the pipeline cache key.
    pub signature: u64,
    pub wgsl: &'a str,
    pub uniform_size: usize,
    pub target_format: wgpu::TextureFormat,
}

pub(crate) struct MaterialPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_group: wgpu::BindGroup,
    pub uniform_bind_group: Option<wgpu::BindGroup>,
}

pub(crate) struct EffectPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_group: wgpu::BindGroup,
    pub tex_bind_layout: wgpu::BindGroupLayout,
}

#[derive(Default)]
pub(crate) struct MaterialPipelineCache {
    pipelines: FxHashMap<u64, MaterialPipelineEntry>,
    effects: FxHashMap<u64, EffectPipelineEntry>,
    material_compositions: FxHashMap<u64, MaterialComposition>,
    overlay_compositions: FxHashMap<u64, MaterialComposition>,
    effect_compositions: FxHashMap<u64, EffectComposition>,
    material_composition_count: usize,
    overlay_composition_count: usize,
    effect_composition_count: usize,
}

impl MaterialPipelineCache {
    pub(crate) fn compose_material(&mut self, paint: &LayerPaint) -> (u64, MaterialComposition) {
        let signature = composition_signature(paint, Phase::Material);
        if let Some(cached) = self.material_compositions.get(&signature) {
            return (signature, cached.clone());
        }
        let composed = Arc::new(riode_primitives::compose_material_shader(paint));
        remember_composition(
            &mut self.material_compositions,
            &mut self.material_composition_count,
            signature,
            composed.clone(),
        );
        (signature, composed)
    }

    pub(crate) fn compose_after_children(
        &mut self,
        paint: &LayerPaint,
    ) -> (u64, MaterialComposition) {
        let signature = composition_signature(paint, Phase::Overlay);
        if let Some(cached) = self.overlay_compositions.get(&signature) {
            return (signature, cached.clone());
        }
        let composed = Arc::new(riode_primitives::compose_after_children_shader(paint));
        remember_composition(
            &mut self.overlay_compositions,
            &mut self.overlay_composition_count,
            signature,
            composed.clone(),
        );
        (signature, composed)
    }

    pub(crate) fn compose_effect(&mut self, paint: &LayerPaint) -> (u64, EffectComposition) {
        let signature = effect_signature(paint);
        if let Some(cached) = self.effect_compositions.get(&signature) {
            return (signature, cached.clone());
        }
        let composed = Arc::new(riode_primitives::compose_effect_shader(paint));
        remember_composition(
            &mut self.effect_compositions,
            &mut self.effect_composition_count,
            signature,
            composed.clone(),
        );
        (signature, composed)
    }

    pub(crate) fn get_or_create(
        &mut self,
        spec: MaterialPipelineSpec<'_>,
    ) -> &MaterialPipelineEntry {
        self.pipelines
            .entry(spec.signature)
            .or_insert_with(|| create_material_pipeline(spec))
    }

    pub(crate) fn get_or_create_effect(
        &mut self,
        spec: EffectPipelineSpec<'_>,
    ) -> &EffectPipelineEntry {
        self.effects
            .entry(spec.signature)
            .or_insert_with(|| create_effect_pipeline(spec))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode::foundation::{Geo, Material, Stage};

    struct TestStage(&'static str, usize);

    impl Stage for TestStage {
        fn wgsl_source(&self) -> &'static str {
            self.0
        }
        fn uniform_size(&self) -> usize {
            self.1
        }
        fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    }

    fn paint(source: &'static str) -> LayerPaint {
        LayerPaint {
            surface: Some(Material::collect([TestStage(source, 0)])),
            ..LayerPaint::default()
        }
    }

    #[test]
    fn equal_stage_code_shares_one_composition_across_allocations() {
        let mut cache = MaterialPipelineCache::default();
        let (sig_a, shader_a) = cache.compose_material(&paint("%shared%"));
        let (sig_b, shader_b) = cache.compose_material(&paint("%shared%"));
        assert_eq!(sig_a, sig_b);
        assert!(
            Arc::ptr_eq(&shader_a, &shader_b),
            "same stage code must reuse the composed shader"
        );
    }

    #[test]
    fn different_stage_code_gets_a_distinct_signature() {
        let first = paint("%one%");
        let second = paint("%two%");
        assert_ne!(
            composition_signature(&first, Phase::Material),
            composition_signature(&second, Phase::Material)
        );
    }
}
