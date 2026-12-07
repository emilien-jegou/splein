// Responsibility: Caches compiled WGSL shaders, pipelines, and permanent dynamic uniform bind groups.

use riode::foundation::{BlendMode, Chain, LayerPaint};
use riode_primitives::{Fusion, GroupPhase};
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

type GroupComposition = Arc<riode_primitives::ComposedGroup>;

/// Bytes of `ElementGeo` in the composed WGSL.
///
/// A uniform binding's `min_binding_size` must be at least the shader struct's size, or wgpu
/// reports the binding as *not available in the pipeline layout* rather than as a size
/// mismatch — at pipeline build, on the first frame that composes a group. The lane count
/// comes from the crate that owns the struct, which tests it against the WGSL it emits.
pub(crate) const ELEMENT_GEO_BYTES: u64 = riode_primitives::ELEMENT_GEO_LANES as u64 * 4;
const MAX_COMPOSITIONS: usize = 768;

#[path = "material_pipeline/lru.rs"]
mod lru;
mod bind_groups;
use lru::Lru;
mod create;
pub(crate) use bind_groups::{CaptureGroupSpec, EffectGroupSpec};
use bind_groups::BindGroupCache;
use create::{create_effect_pipeline, create_material_pipeline};

fn hash_pass(pass: &dyn riode::foundation::Pass, hasher: &mut rustc_hash::FxHasher) {
    pass.uniform_size().hash(hasher);
    (pass.blend_mode() as u8).hash(hasher);
    pass.needs().bits().hash(hasher);
    riode_primitives::body_of(pass).hash(hasher);
}

fn hash_passes<'a, I>(passes: I, hasher: &mut rustc_hash::FxHasher)
where
    I: Iterator<Item = &'a dyn riode::foundation::Pass>,
{
    let mut count = 0usize;
    for pass in passes {
        count += 1;
        hash_pass(pass, hasher);
    }
    count.hash(hasher);
}

/// Hashes a paint's mask into the module's signature.
///
/// A mask is *code*, not values: its stages are emitted into the group's module under their own
/// entry points, and each operator decides which line combines it with the coverage so far. So a
/// masked paint and an unmasked one with the same passes do not share a module, and neither do two
/// masks built from the same stages in a different order. Leaving this out of the key is how five
/// tiles of one lab drew one tile's cut: the first composition that was built served all five,
/// while each wrote its own uniforms into it — a mask of the wrong shape, in the wrong phase.
fn hash_mask(mask: Option<&riode::foundation::Mask>, hasher: &mut rustc_hash::FxHasher) {
    let Some(mask) = mask.filter(|mask| !mask.is_empty()) else {
        0usize.hash(hasher);
        return;
    };
    mask.stages().len().hash(hasher);
    for stage in mask.stages() {
        (stage.op as u8).hash(hasher);
        hash_pass(&*stage.pass, hasher);
    }
}

/// Signature of the generated module: pass code, layout sizes, and blend/backdrop behaviour.
/// Paint *values* live in uniforms, so two bundles with the same pass sequence share one
/// composition and one pipeline.
///
/// The fusion partition is part of it: group 0 of a two-pass composite chain is the whole chain
/// when fused and the first pass alone under `OnePerPass`, and the two modules are different
/// code for the same paint. Leaving it out of the key served one arm's module to the other.
fn composition_signature(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    fusion: Fusion,
) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    (phase as u8).hash(&mut hasher);
    (fusion == Fusion::OnePerPass).hash(&mut hasher);
    // Every pass of the phase, plus which group this is: two groups of one chain share
    // nothing but their paint, and the group's input and blend are part of its module.
    group.hash(&mut hasher);
    let shape = paint.shape.as_ref();
    match phase {
        GroupPhase::Composite => {
            let landing = paint.composite.as_ref().map_or(BlendMode::Normal, Chain::landing);
            (landing as u8).hash(&mut hasher);
            0usize.hash(&mut hasher);
            if let Some(chain) = paint.composite.as_ref() {
                hash_passes(chain.passes().iter().map(|pass| &**pass), &mut hasher);
            }
        }
        GroupPhase::Surface | GroupPhase::Overlay => {
            match shape {
                Some(shape) => hash_passes(shape.passes().iter().map(|pass| &**pass), &mut hasher),
                None => 0usize.hash(&mut hasher),
            }
            let chain = match phase {
                GroupPhase::Surface => paint.surface.as_ref(),
                _ => paint.after_children.as_ref(),
            };
            if let Some(chain) = chain {
                hash_passes(chain.passes().iter().map(|pass| &**pass), &mut hasher);
            } else {
                0usize.hash(&mut hasher);
            }
        }
    }
    hash_mask(paint.mask.as_ref(), &mut hasher);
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
    /// Whether the group samples the parent capture, which adds its bind group.
    pub needs_capture: bool,
    /// Whether the group samples the one before it, which adds its own.
    pub needs_accumulated: bool,
    /// Write the group's colour as-is instead of blending it onto the target. True for every
    /// group but the last: an intermediate group *is* the accumulation the next one reads, so
    /// blending it onto what it replaces would composite it twice.
    pub replace: bool,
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
    /// Whether the group begins from the previous group's output.
    pub needs_accumulated: bool,
    /// Write the colour as-is: every group but the phase's last.
    pub replace: bool,
}

pub(crate) struct MaterialPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_group: wgpu::BindGroup,
    pub uniform_bind_group: Option<wgpu::BindGroup>,
    /// Present when the group samples the parent capture: the layout its per-layer bind group
    /// is built against, and the group index it takes.
    pub capture_layout: Option<wgpu::BindGroupLayout>,
    /// Present when the group begins from the previous group's output.
    pub accumulated_layout: Option<wgpu::BindGroupLayout>,
}

pub(crate) struct EffectPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_group: wgpu::BindGroup,
    pub tex_bind_layout: wgpu::BindGroupLayout,
    /// Present when the group begins from the previous group's output.
    pub accumulated_layout: Option<wgpu::BindGroupLayout>,
}

pub(crate) struct MaterialPipelineCache {
    pipelines: FxHashMap<u64, Rc<MaterialPipelineEntry>>,
    effects: FxHashMap<u64, Rc<EffectPipelineEntry>>,
    /// Compiled modules, bounded and evicted least-recently-used: the group a frame is about to
    /// draw again must not be the one that goes.
    compositions: Lru<(GroupPhase, u64), GroupComposition>,
    /// The groups that name a view, which outlive the draw that built them.
    bind_groups: std::cell::RefCell<BindGroupCache>,
    /// The process's pipeline cache. Held here rather than passed with every spec because a
    /// material pipeline is compiled at the moment a new paint shape appears, deep inside the
    /// draw path, where no caller has the cache in hand.
    cache: Option<wgpu::PipelineCache>,
}

impl Default for MaterialPipelineCache {
    fn default() -> Self {
        Self {
            pipelines: FxHashMap::default(),
            effects: FxHashMap::default(),
            compositions: Lru::new(MAX_COMPOSITIONS),
            bind_groups: std::cell::RefCell::default(),
            cache: None,
        }
    }
}

impl MaterialPipelineCache {
    /// The same cache, compiling into the process's pipeline cache.
    pub(crate) fn with_cache(mut self, cache: Option<&wgpu::PipelineCache>) -> Self {
        self.cache = cache.cloned();
        self
    }
}

impl MaterialPipelineCache {
    /// Compiles (or reuses) the module for one fusion group of one phase.
    pub(crate) fn compose(
        &mut self,
        paint: &LayerPaint,
        phase: GroupPhase,
        group: usize,
        fusion: Fusion,
    ) -> (u64, GroupComposition) {
        let signature = composition_signature(paint, phase, group, fusion);
        if let Some(cached) = self.compositions.get(&(phase, signature)) {
            return (signature, cached);
        }
        let started = crate::renderer::encode_census::enabled().then(std::time::Instant::now);
        let composed = Arc::new(riode_primitives::compose_group(paint, phase, group, fusion));
        if let Some(started) = started {
            crate::renderer::encode_census::composition(started.elapsed());
        }
        // The declaration is a property of the group, so it is announced where the group is
        // born: once per composition, not once per draw.
        if riode::runtime::frame_trace::enabled() {
            riode::runtime::frame_trace::event(
                "compose",
                format_args!(
                    "signature={signature:x} phase={phase:?} group={group} groups={} cached={} {}",
                    riode_primitives::group_count(paint, phase, fusion),
                    self.compositions.len(),
                    composed.declaration(),
                ),
            );
        }
        self.compositions.insert((phase, signature), composed.clone());
        (signature, composed)
    }

    /// The pipeline for one group of one phase, compiled on first use.
    ///
    /// Handed out as a shared handle so a caller can hold it while it borrows the cache again
    /// for that draw's bind groups.
    pub(crate) fn get_or_create(
        &mut self,
        spec: MaterialPipelineSpec<'_>,
    ) -> Rc<MaterialPipelineEntry> {
        let cache = self.cache.clone();
        self.pipelines
            .entry(spec.signature ^ u64::from(spec.replace))
            .or_insert_with(|| Rc::new(create_material_pipeline(spec, cache.as_ref())))
            .clone()
    }

    /// Drops the cached entries, whose bind groups pin the material ring buffers.
    ///
    /// Called when those buffers are replaced: the composed modules are kept (they are pure
    /// functions of the paint), the pipelines and bind groups are rebuilt against the new
    /// buffers on next use.
    pub(crate) fn forget_dynamic_bind_groups(&mut self) {
        self.pipelines.clear();
        self.effects.clear();
        self.bind_groups.borrow_mut().clear();
    }

    pub(crate) fn get_or_create_effect(
        &mut self,
        spec: EffectPipelineSpec<'_>,
    ) -> Rc<EffectPipelineEntry> {
        let cache = self.cache.clone();
        self.effects
            .entry(spec.signature)
            .or_insert_with(|| Rc::new(create_effect_pipeline(spec, cache.as_ref())))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode::foundation::{Geo, Chain, Pass};

    struct TestStage(&'static str, usize);

    impl Pass for TestStage {
        fn own_body(&self) -> Option<&'static str> {
            Some(self.0)
        }
        fn uniform_size(&self) -> usize {
            self.1
        }
        fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    }

    fn paint(source: &'static str) -> LayerPaint {
        LayerPaint {
            surface: Some(Chain::collect([TestStage(source, 0)])),
            ..LayerPaint::default()
        }
    }

    #[test]
    fn equal_stage_code_shares_one_composition_across_allocations() {
        let mut cache = MaterialPipelineCache::default();
        let (sig_a, shader_a) = cache.compose(&paint("%shared%"), GroupPhase::Surface, 0, Fusion::Fused);
        let (sig_b, shader_b) = cache.compose(&paint("%shared%"), GroupPhase::Surface, 0, Fusion::Fused);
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
            composition_signature(&first, GroupPhase::Surface, 0, Fusion::Fused),
            composition_signature(&second, GroupPhase::Surface, 0, Fusion::Fused)
        );
    }
}
