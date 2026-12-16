// Responsibility: Caches compiled WGSL shaders, pipelines, and permanent dynamic uniform bind groups.

use riode_core::foundation::{BlendMode, Chain, LayerPaint};
use crate::compose::{Fusion, GroupPhase, Lane};
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

type GroupComposition = Arc<crate::compose::ComposedGroup>;

/// Bytes of `ElementGeo` in the composed WGSL.
///
/// A uniform binding's `min_binding_size` must be at least the shader struct's size, or wgpu
/// reports the binding as *not available in the pipeline layout* rather than as a size
/// mismatch — at pipeline build, on the first frame that composes a group. The lane count
/// comes from the crate that owns the struct, which tests it against the WGSL it emits.
pub(crate) const ELEMENT_GEO_BYTES: u64 = crate::compose::ELEMENT_GEO_LANES as u64 * 4;
const MAX_COMPOSITIONS: usize = 768;

#[path = "material_pipeline/lru.rs"]
mod lru;
#[path = "material_pipeline/compiled.rs"]
mod compiled;
#[path = "material_pipeline/lookup.rs"]
mod lookup;
#[path = "material_pipeline/prewarm.rs"]
mod prewarm;
mod bind_groups;
use lru::Lru;
mod create;
pub(crate) use bind_groups::{CaptureGroupSpec, EffectGroupSpec};
use bind_groups::BindGroupCache;
use compiled::{Compiled, PipelineKey};
use prewarm::Prewarm;

/// Which shader a pass compiles into: the same definition the chunk key hashes.
///
/// Not a local enumeration — `riode_core::foundation::hash_descriptor` is the one place that says what a
/// pass declares, because two enumerations drift and the fact one of them forgot is a cache hit for
/// a program that changed. `space` had already drifted that way: `compose_group` emits the gamma
/// wrapping from it, and this function did not hash it, so two paints differing only in a pass's
/// declared space shared a module.
fn hash_pass(pass: &dyn riode_core::foundation::Pass, hasher: &mut rustc_hash::FxHasher) {
    riode_core::foundation::hash_descriptor(pass, hasher);
}

fn hash_passes<'a, I>(passes: I, hasher: &mut rustc_hash::FxHasher)
where
    I: Iterator<Item = &'a dyn riode_core::foundation::Pass>,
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
fn hash_mask(mask: Option<&riode_core::foundation::Mask>, hasher: &mut rustc_hash::FxHasher) {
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
/// code for the same paint. Leaving it out of the key served one arm's module to the other. The
/// lane is there for the same reason, one axis over.
fn composition_signature(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    fusion: Fusion,
    lane: Lane,
    mask_cut: riode_core::scene::command::MaskCut,
) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    (phase as u8).hash(&mut hasher);
    // Where the mask cuts changes the emitted body — the same paint is a cut surface in one node and
    // an uncut one in another — so it is part of what a module is.
    mask_cut.hash(&mut hasher);
    // A batched module is different code for the same passes — arrays of slots instead of one
    // dynamic-offset block — so the lane is part of what a signature names. Every key in this
    // file is a signature, which is why nothing else had to learn about it.
    lane.hash(&mut hasher);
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

/// The key the batch planner groups instance records under: which program a surface draws,
/// independent of where any of its elements sit.
///
/// The paint's address cannot be that key. `Chain::collect` allocates a fresh `Arc` per element,
/// so a page of one `fill=` hands every box its own `LayerPaint` and nothing ever groups: at 2048
/// boxes the planner reported `merged_draws` 0 and 2051 draws, each costing the backend ~2.5 µs of
/// CPU to submit for ~0.09 µs of GPU work. What a batch needs instead is equality of the
/// *program*, and this cache's signature already is exactly that — the pass code of both phases
/// of the surface, the mask as code, and the lane.
///
/// One call answers for every group of the phase, not only group 0: `composition_signature`
/// hashes the shape list and the surface list whole whatever `group` it is asked about, so two
/// paints agreeing here agree on every group the draw will run, and agree on how many there are.
/// A loop over the groups would have to know the fusion partition to enumerate them, and learn
/// nothing this does not say.
pub(crate) fn batched_surface_key(paint: &LayerPaint) -> u64 {
    composition_signature(
        paint,
        GroupPhase::Surface,
        0,
        Fusion::Fused,
        Lane::Instances,
        riode_core::scene::command::MaskCut::Surface,
    )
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
    /// How many elements the module's draw stamps: a batched module is a different module — and a
    /// different pipeline, its bind group layouts carry the slots arrays — for the same paint.
    pub lane: Lane,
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
    /// How many elements this pipeline's module stamps. The draw needs it to know whether the geo
    /// group takes a second dynamic offset for the slots array, and it is the shader's own
    /// question answered once, where the pipeline was compiled.
    pub lane: Lane,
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
    /// Keyed on the composition signature *and* the `replace` arm.
    ///
    /// The signature used to be folded with the flag (`signature ^ u64::from(replace)`), so two
    /// compositions one bit apart in the hash shared a slot and the second arm of one of them was
    /// handed the other's blend.
    pipelines: FxHashMap<(u64, bool), Rc<MaterialPipelineEntry>>,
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
    /// Pipelines the compile thread delivered that no draw has claimed yet.
    ready: FxHashMap<PipelineKey, Compiled>,
    /// The compile thread, once a device is known.
    prewarm: Option<Prewarm>,
    /// Whether this frame may hand a compile to the thread and draw nothing, instead of compiling
    /// inline. False for an offscreen render: it has no previous frame to leave on screen and its
    /// caller asked for pixels.
    may_defer: bool,
    /// Set when a draw of this frame gave up waiting for a pipeline.
    deferred: bool,
    /// Set when this frame compiled a pipeline itself instead of handing it to the thread.
    ///
    /// The disk cache needs it for the same reason it needs `collect_compiled`'s answer: an inline
    /// compile adds to the cache too, and a write-back that only listened to the thread would leave
    /// every offscreen render's pipelines unpersisted.
    compiled_inline: bool,
}

impl Default for MaterialPipelineCache {
    fn default() -> Self {
        Self {
            pipelines: FxHashMap::default(),
            effects: FxHashMap::default(),
            compositions: Lru::new(MAX_COMPOSITIONS),
            bind_groups: std::cell::RefCell::default(),
            cache: None,
            ready: FxHashMap::default(),
            prewarm: None,
            may_defer: false,
            deferred: false,
            compiled_inline: false,
        }
    }
}

impl MaterialPipelineCache {
    /// The same cache, compiling into the process's pipeline cache.
    pub(crate) fn with_cache(mut self, cache: Option<&wgpu::PipelineCache>) -> Self {
        self.cache = cache.cloned();
        self
    }

    /// The same cache, compiling what it misses on a thread of its own.
    ///
    /// Without this the cache compiles inline, which is what an offscreen render and a cache in a
    /// unit test want: both asked for pixels, and neither has a previous frame to leave up.
    pub(crate) fn with_prewarm(mut self, device: Arc<wgpu::Device>, threads: usize) -> Self {
        self.prewarm = Some(Prewarm::new(device, self.cache.clone(), threads));
        self
    }

    /// Whether this frame may defer a pipeline instead of compiling it.
    pub(crate) fn set_may_defer(&mut self, may_defer: bool) {
        self.may_defer = may_defer;
    }

    /// Whether any draw of this frame gave up waiting for a pipeline.
    ///
    /// Clearing on read: the answer belongs to the frame that asked, and the frame after it says
    /// for itself.
    pub(crate) fn take_deferred(&mut self) -> bool {
        std::mem::take(&mut self.deferred)
    }

    /// Whether any pipeline of this frame was compiled inline, clearing the answer.
    pub(crate) fn take_inline_compiles(&mut self) -> bool {
        std::mem::take(&mut self.compiled_inline)
    }

    /// How many compiles the thread still owes, as of the last frame.
    pub(crate) fn compiling(&self) -> usize {
        self.prewarm.as_ref().map_or(0, Prewarm::in_flight)
    }

    /// Files whatever the compile thread finished since the last call.
    ///
    /// Once per frame and before any draw: a pipeline that landed is only useful to a
    /// `get_or_create` that can see it. Reports whether any did, which is the same question the
    /// disk cache asks before it serialises.
    pub(crate) fn collect_compiled(&mut self) -> bool {
        let Some(prewarm) = self.prewarm.as_mut() else {
            return false;
        };
        let ready = prewarm.take_ready();
        let landed = !ready.is_empty();
        for compiled in ready {
            self.ready.insert(compiled.key(), compiled);
        }
        landed
    }
}

#[cfg(test)]
#[path = "material_pipeline/tests.rs"]
mod tests;
