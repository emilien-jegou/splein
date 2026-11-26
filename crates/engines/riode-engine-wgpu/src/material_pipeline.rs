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

fn remember_composition<T>(
    cache: &mut FxHashMap<u64, Vec<(LayerPaint, Arc<T>)>>,
    count: &mut usize,
    signature: u64,
    paint: &LayerPaint,
    composed: Arc<T>,
) {
    cache
        .entry(signature)
        .or_default()
        .push((paint.clone(), composed));
    *count += 1;
    while *count > MAX_COMPOSITIONS_PER_KIND {
        let Some(key) = cache.keys().next().copied() else {
            break;
        };
        let remove_bucket = if let Some(entries) = cache.get_mut(&key) {
            entries.pop();
            entries.is_empty()
        } else {
            false
        };
        if remove_bucket {
            cache.remove(&key);
        }
        *count -= 1;
    }
}

fn paint_signature(paint: &LayerPaint) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    let pointers = [
        paint
            .underlay
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .shape
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .surface
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .after_children
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .composite
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
    ];
    pointers.hash(&mut hasher);
    hasher.finish()
}

pub(crate) struct MaterialPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_layout: wgpu::BindGroupLayout,
    pub geo_bind_group: wgpu::BindGroup,
    pub uniform_bind_layout: Option<wgpu::BindGroupLayout>,
    pub uniform_bind_group: Option<wgpu::BindGroup>,
}

pub(crate) struct EffectPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_layout: wgpu::BindGroupLayout,
    pub geo_bind_group: wgpu::BindGroup,
    pub tex_bind_layout: wgpu::BindGroupLayout,
}

#[derive(Default)]
pub(crate) struct MaterialPipelineCache {
    pipelines: FxHashMap<Arc<str>, MaterialPipelineEntry>,
    effects: FxHashMap<Arc<str>, EffectPipelineEntry>,
    material_compositions: FxHashMap<u64, Vec<(LayerPaint, MaterialComposition)>>,
    overlay_compositions: FxHashMap<u64, Vec<(LayerPaint, MaterialComposition)>>,
    effect_compositions: FxHashMap<u64, Vec<(LayerPaint, EffectComposition)>>,
    material_composition_count: usize,
    overlay_composition_count: usize,
    effect_composition_count: usize,
}

impl MaterialPipelineCache {
    pub(crate) fn compose_material(&mut self, paint: &LayerPaint) -> MaterialComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .material_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_material_shader(paint));
        remember_composition(
            &mut self.material_compositions,
            &mut self.material_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub(crate) fn compose_after_children(&mut self, paint: &LayerPaint) -> MaterialComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .overlay_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_after_children_shader(paint));
        remember_composition(
            &mut self.overlay_compositions,
            &mut self.overlay_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub(crate) fn compose_effect(&mut self, paint: &LayerPaint) -> EffectComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .effect_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_effect_shader(paint));
        remember_composition(
            &mut self.effect_compositions,
            &mut self.effect_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub(crate) fn get_or_create(
        &mut self,
        device: &wgpu::Device,
        material_geo_buf: &wgpu::Buffer,
        material_uniform_buf: &wgpu::Buffer,
        wgsl: &str,
        uniform_size: usize,
        target_format: wgpu::TextureFormat,
    ) -> &MaterialPipelineEntry {
        if !self.pipelines.contains_key(wgsl) {
            let entry = create_material_pipeline(
                device,
                material_geo_buf,
                material_uniform_buf,
                wgsl,
                uniform_size,
                target_format,
            );
            self.pipelines.insert(Arc::from(wgsl), entry);
        }
        self.pipelines
            .get(wgsl)
            .expect("inserted material pipeline")
    }

    pub(crate) fn get_or_create_effect(
        &mut self,
        device: &wgpu::Device,
        ortho_buf: &wgpu::Buffer,
        material_geo_buf: &wgpu::Buffer,
        wgsl: &str,
        uniform_size: usize,
        target_format: wgpu::TextureFormat,
    ) -> &EffectPipelineEntry {
        if !self.effects.contains_key(wgsl) {
            let entry = create_effect_pipeline(
                device,
                ortho_buf,
                material_geo_buf,
                wgsl,
                uniform_size,
                target_format,
            );
            self.effects.insert(Arc::from(wgsl), entry);
        }
        self.effects.get(wgsl).expect("inserted effect pipeline")
    }
}
