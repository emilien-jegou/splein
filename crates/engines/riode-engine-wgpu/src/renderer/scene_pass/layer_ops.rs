// Responsibility: Opens layer render targets and executes their WGPU composites.

use super::imports::*;

use super::layer_trace::{BeginLayerTrace, CompositeTrace, TargetTrace};
use super::pass_state::{apply_scissor, erase_pass};
use composite_chain::CompositeChain;
pub(super) use end::CompositeEnd;
pub(super) use retained::LayerKeyInputs;
pub(super) use retained::RetainedBegin;
use super::ScenePassExecutor;
use riode_primitives::GroupPhase;

#[path = "layer_ops/backdrop.rs"]
mod backdrop;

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
        region_sized: bool,
    ) -> (LayerTarget, bool) {
        let LayerRegions {
            region,
            content,
            fresh,
            cache,
        } = regions;
        let needs_backdrop = Self::layer_needs_backdrop(paint);
        let target = Self::layer_target(region, region_sized, self.sw, self.sh);
        // The nesting depth names the frame's layer stack; the slot names a pooled target. They
        // were the same number until targets were chosen by size, and only the depth may be
        // handed to the frame plan.
        let depth = self.layers.stack.len();
        let mut hit = false;
        let cached = cache.and_then(|cache| {
            if needs_backdrop {
                return None;
            }
            let scale_q16 = (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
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
                    src_origin_buf: &self.buffers.src_origin_buf,
                });
            Some(cache.key)
        });
        // The chain depth is a property of the capture and of the widest radius this paint
        // asks for, not of the layer region: computed once, used both to allocate the
        // snapshot's levels and to build them.
        let mips = if needs_backdrop {
            Self::backdrop_mips(
                self.sw,
                self.sh,
                Self::backdrop_sigma(paint, content, self.scale),
            )
        } else {
            0
        };
        // A retained layer keeps its own texture, so it takes no pooled slot at all.
        let (slot, backdrop_slot) = if cached.is_some() {
            (depth, None)
        } else {
            self.ensure_layer_slot(needs_backdrop, target, mips)
        };
        self.trace_begin_layer(slot, needs_backdrop, region, content);

        let backdrop = if let Some(backdrop_slot) = backdrop_slot {
            let snapshot = Self::backdrop_rect(paint, region, content, self.scale);
            let margin = (snapshot.width - content.width).max(0.0) * 0.5;
            if self.record {
                // Before the layer's own target is declared: a capture is the parent's pixels.
                self.plan.record_capture(
                    ResourceSpec {
                        role: Role::Capture,
                        width: self.sw,
                        height: self.sh,
                        format: Format::Rgba16Float,
                        mips,
                    },
                    u16::try_from(mips).unwrap_or(u16::MAX),
                    snapshot,
                );
            }
            self.copy_backdrop(enc_ptr, backdrop_slot, &snapshot, margin);
            // The copy leaves the snapshot sharp and single-level; whatever the composite
            // asked for beyond that is built here, while the layer is still the innermost.
            self.prepare_backdrop(enc_ptr, backdrop_slot, mips);
            Some(backdrop_slot)
        } else {
            None
        };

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
            cached,
            retained_composite: None,
            keep,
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
        if !riode::runtime::frame_trace::enabled() {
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
        if !riode::runtime::frame_trace::enabled() {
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
