// Responsibility: How the cache answers a draw — a resident pipeline, a compile in flight, or an
// inline compile — and the one flag that says a frame gave up waiting.

use super::super::compose::{Fusion, GroupPhase};
use super::compiled::{Compiled, PipelineKey};
use super::create::{
    create_effect_pipeline, create_material_pipeline, effect_entry, material_entry,
};
use super::prewarm::Request;
use super::{
    composition_signature, EffectPipelineEntry, EffectPipelineSpec, GroupComposition,
    MaterialPipelineCache, MaterialPipelineEntry, MaterialPipelineSpec,
};
use riode_core::foundation::LayerPaint;
use std::rc::Rc;
use std::sync::Arc;

impl MaterialPipelineCache {
    /// Compiles (or reuses) the module for one fusion group of one phase.
    ///
    /// Six names because a group *is* six things: the paint, the phase, which fusion group of it,
    /// the partition, and now the lane. Bundling four of them into a struct would be a struct with
    /// four fields where the only producer is the one caller that has them.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn compose(
        &mut self,
        paint: &LayerPaint,
        phase: GroupPhase,
        group: usize,
        fusion: Fusion,
        lane: super::super::compose::Lane,
        mask_cut: riode_core::scene::command::MaskCut,
    ) -> (u64, GroupComposition) {
        let signature = composition_signature(paint, phase, group, fusion, lane, mask_cut);
        if let Some(cached) = self.compositions.get(&(phase, signature)) {
            return (signature, cached);
        }
        let started = crate::renderer::encode_census::enabled().then(std::time::Instant::now);
        let composed = Arc::new(
            super::super::compose::compose_lane()
                .paint(paint)
                .phase(phase)
                .group(group)
                .fusion(fusion)
                .lane(lane)
                .mask_cut(mask_cut)
                .call(),
        );
        if let Some(started) = started {
            crate::renderer::encode_census::composition(started.elapsed());
        }
        // The declaration is a property of the group, so it is announced where the group is
        // born: once per composition, not once per draw.
        if riode_core::runtime::frame_trace::enabled() {
            riode_core::runtime::frame_trace::event(
                "compose",
                format_args!(
                    "signature={signature:x} phase={phase:?} group={group} groups={} cached={} {}",
                    super::super::compose::group_count(paint, phase, fusion),
                    self.compositions.len(),
                    composed.declaration(),
                ),
            );
        }
        self.compositions
            .insert((phase, signature), composed.clone());
        (signature, composed)
    }

    /// The pipeline for one group of one phase, compiled on first use.
    ///
    /// Handed out as a shared handle so a caller can hold it while it borrows the cache again
    /// for that draw's bind groups. `None` means the pipeline is still compiling on the thread:
    /// the caller must not draw this group, and the frame must not be presented.
    pub(crate) fn get_or_create(
        &mut self,
        spec: MaterialPipelineSpec<'_>,
    ) -> Option<Rc<MaterialPipelineEntry>> {
        let slot = (spec.signature, spec.replace);
        if let Some(entry) = self.pipelines.get(&slot) {
            return Some(entry.clone());
        }
        let key = PipelineKey::material(spec.signature, spec.replace);
        if let Some(Compiled::Material(_, parts)) = self.ready.remove(&key) {
            let entry = Rc::new(material_entry(
                spec.device,
                spec.material_geo_buf,
                spec.material_uniform_buf,
                spec.uniform_size,
                spec.lane,
                parts,
            ));
            self.pipelines.insert(slot, entry.clone());
            return Some(entry);
        }
        if self.may_defer && self.dispatch_material(key, &spec) {
            self.deferred = true;
            return None;
        }
        let cache = self.cache.clone();
        let entry = Rc::new(create_material_pipeline(spec, cache.as_ref()));
        self.pipelines.insert(slot, entry.clone());
        self.compiled_inline = true;
        Some(entry)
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
        // Compiled pipelines survive: their layouts are a function of the device and the WGSL, and
        // their bind groups are built when a draw claims them, against whatever buffers exist then.
    }

    /// The effect pipeline for one group, compiled on first use; `None` while it compiles on the
    /// thread, in which case the caller must not draw the group.
    pub(crate) fn get_or_create_effect(
        &mut self,
        spec: EffectPipelineSpec<'_>,
    ) -> Option<Rc<EffectPipelineEntry>> {
        if let Some(entry) = self.effects.get(&spec.signature) {
            return Some(entry.clone());
        }
        let key = PipelineKey::effect(spec.signature);
        if let Some(Compiled::Effect(_, parts)) = self.ready.remove(&key) {
            let entry = Rc::new(effect_entry(
                spec.device,
                spec.ortho_buf,
                spec.material_geo_buf,
                parts,
            ));
            self.effects.insert(spec.signature, entry.clone());
            return Some(entry);
        }
        if self.may_defer && self.dispatch_effect(key, &spec) {
            self.deferred = true;
            return None;
        }
        let cache = self.cache.clone();
        let entry = Rc::new(create_effect_pipeline(spec, cache.as_ref()));
        self.effects.insert(spec.signature, entry.clone());
        self.compiled_inline = true;
        Some(entry)
    }

    /// Hands one material compile to the thread. `false` means there is no thread to hand it to,
    /// so the caller compiles inline rather than wait for an answer that is never coming.
    fn dispatch_material(&mut self, key: PipelineKey, spec: &MaterialPipelineSpec<'_>) -> bool {
        let Some(prewarm) = self.prewarm.as_mut() else {
            return false;
        };
        if prewarm.is_compiling(key) {
            return true;
        }
        riode_core::runtime::frame_trace::event(
            "prewarm.dispatch",
            format_args!("key={key:?} kind=material wgsl={}", spec.wgsl.len()),
        );
        prewarm.request(Request::Material {
            key,
            wgsl: spec.wgsl.to_owned(),
            uniform_size: spec.uniform_size,
            target_format: spec.target_format,
            needs_capture: spec.needs_capture,
            needs_accumulated: spec.needs_accumulated,
            lane: spec.lane,
        })
    }

    /// The same hand-off for an effect pipeline.
    fn dispatch_effect(&mut self, key: PipelineKey, spec: &EffectPipelineSpec<'_>) -> bool {
        let Some(prewarm) = self.prewarm.as_mut() else {
            return false;
        };
        if prewarm.is_compiling(key) {
            return true;
        }
        riode_core::runtime::frame_trace::event(
            "prewarm.dispatch",
            format_args!("key={key:?} kind=effect wgsl={}", spec.wgsl.len()),
        );
        prewarm.request(Request::Effect {
            key,
            wgsl: spec.wgsl.to_owned(),
            uniform_size: spec.uniform_size,
            target_format: spec.target_format,
            needs_accumulated: spec.needs_accumulated,
            replace: spec.replace,
        })
    }
}
