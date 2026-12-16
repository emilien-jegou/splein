// Responsibility: Opens layer render targets and executes their WGPU composites.

use super::imports::*;

use super::super::super::compose::GroupPhase;
use super::layer_trace::{BeginLayerTrace, CompositeTrace, TargetTrace};
use super::pass_state::{apply_scissor, erase_pass};
use super::{CaptureJoin, ScenePassExecutor};
use composite_chain::CompositeChain;
pub(super) use end::CompositeEnd;
pub(super) use retained::LayerKeyInputs;
pub(super) use retained::RetainedBegin;

#[path = "layer_ops/backdrop.rs"]
mod backdrop;

#[cfg(test)]
#[path = "layer_ops/test_support.rs"]
pub(crate) mod test_support;
pub(super) use backdrop::CaptureOpen;
pub(crate) use spec::CAPTURE_CLASS;

#[path = "layer_ops/composite_chain.rs"]
mod composite_chain;

#[path = "layer_ops/end.rs"]
mod end;

#[path = "layer_ops/retained.rs"]
mod retained;
#[path = "layer_ops/snapshot.rs"]
mod snapshot;

#[path = "layer_ops/spec.rs"]
mod spec;

/// Region pair carried through layer begin/composite.
pub(super) struct LayerRegions<'a> {
    pub region: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
    pub fresh: bool,
    pub cache: Option<LayerCache>,
}

/// Retained-cache identity carried by a layer begin.
#[derive(Clone, Copy)]
pub(crate) struct LayerCache {
    pub key: LayerKey,
    pub revision: u64,
}

/// Draw range and scissor for a composite pass.
pub(super) struct CompositeRange<'a> {
    pub scissor: &'a Option<ResolvedRect>,
    pub content: &'a ResolvedRect,
    pub start: u32,
    pub count: u32,
}

impl<'a> ScenePassExecutor<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_begin_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        regions: LayerRegions<'_>,
        paint: &LayerPaint,
        mask_cut: riode_core::scene::command::MaskCut,
        region_sized: bool,
        resolution: f32,
        capture: Option<CaptureJoin>,
    ) -> (LayerTarget, bool) {
        let LayerRegions {
            region,
            content,
            fresh,
            cache,
        } = regions;
        let needs_backdrop = Self::layer_needs_backdrop(paint);
        let target = Self::layer_target(region, region_sized, self.sw, self.sh, resolution);
        // The nesting depth names the frame's layer stack; the slot names a pooled target. They
        // were the same number until targets were chosen by size, and only the depth may be
        // handed to the frame plan.
        let depth = self.layers.stack.len();
        let mut hit = false;
        let cached = cache.and_then(|cache| {
            if needs_backdrop {
                return None;
            }
            let scale_q16 = texel::q16(crate::glyph::quantize_raster_scale(self.scale));
            hit = self
                .layers
                .ensure_cached(crate::renderer::layers::CachedSlotSpec {
                    device: &self.gpu.device,
                    filter_layout: &self.pipes.filter_layout,
                    key: cache.key,
                    revision: cache.revision,
                    scale_q16,
                    sw: target.width,
                    sh: target.height,
                    origin: target.origin,
                    device_extent: (target.device_width, target.device_height),
                    src_origin_buf: &self.buffers.src_origin_buf,
                });
            Some(cache.key)
        });
        // What the snapshot covers, then the allocation the pool serves it in. The copy fills the
        // whole allocation, so every texel inside it is current and only a read past the class
        // edge meets the boundary policy. Both are computed here rather than from the parent's
        // surface: a card's capture now costs its own rect plus one class of slack.
        let snapshot = Self::backdrop_rect(paint, region, content, self.scale);
        let allocation = Self::capture_target(
            &capture.map_or(snapshot, |join| join.rect),
            self.capture_parent(),
        );
        // The chain depth is a property of the allocation and of the widest radius this paint
        // asks for: computed once, used both to allocate the snapshot's levels and to build them.
        let mips = self.capture_mips(paint, content, allocation);
        // A retained layer keeps its own texture, so it takes no pooled slot at all.
        let (slot, backdrop_slot) = if cached.is_some() {
            (depth, None)
        } else {
            self.ensure_layer_slot(needs_backdrop, target, allocation, mips)
        };
        self.trace_begin_layer(slot, needs_backdrop, region, content);

        let mut capture_id = None;
        let backdrop = backdrop_slot.inspect(|&slot| {
            capture_id = self.open_capture(CaptureOpen {
                enc_ptr,
                slot,
                region,
                content,
                paint,
                mips,
                allocation,
                capture,
            });
        });

        if self.record {
            self.plan.record_layer(
                depth,
                ResourceSpec {
                    role: Role::Target,
                    width: target.width,
                    height: target.height,
                    format: Format::Rgba16Float,
                    mips: 0,
                },
                capture_id,
            );
        }
        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        // A composite worth keeping: an effect layer whose landing blend is Normal, at any depth.
        // Kept here because `EndLayer` carries no cache identity, and by the time the composite
        // has landed the layer this belongs to is gone.
        let keep = Self::keep_composite(LayerKeyInputs {
            cache,
            paint,
            region,
            content,
            scale: self.scale,
        });
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop,
            target,
            mask_cut,
            cached,
            retained_composite: None,
            keep,
            // Set once the body's pass is actually open: the clear lives in it, so a target
            // nothing drew into is not this layer's to composite.
            opened: false,
        });
        (target, hit)
    }

    pub(super) fn trace_begin_layer(
        &self,
        slot: usize,
        needs_backdrop: bool,
        region: &ResolvedRect,
        content: &ResolvedRect,
    ) {
        if !riode_core::runtime::frame_trace::enabled() {
            return;
        }
        TargetTrace {
            layers: self.layers,
            persistent: &self.gpu.persistent,
            sw: self.sw,
            sh: self.sh,
        }
        .begin(BeginLayerTrace {
            slot,
            needs_backdrop,
            region,
            content,
        });
    }

    fn trace_composite(&self, open: &OpenLayer, paint: &LayerPaint, range: CompositeRange<'_>) {
        let CompositeRange {
            scissor,
            content,
            start,
            count,
        } = range;
        if !riode_core::runtime::frame_trace::enabled() {
            return;
        }
        TargetTrace {
            layers: self.layers,
            persistent: &self.gpu.persistent,
            sw: self.sw,
            sh: self.sh,
        }
        .composite(CompositeTrace {
            source_slot: open.slot,
            backdrop_slot: open.backdrop,
            paint,
            scissor,
            content,
            vertices: (start, count),
        });
    }
}
