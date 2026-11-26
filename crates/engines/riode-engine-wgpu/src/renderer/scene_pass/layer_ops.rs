// Responsibility: Opens layer render targets and executes their WGPU composites.

use super::imports::*;

use super::layer_trace::{BeginLayerTrace, CompositeTrace, TargetTrace};
use super::pass_state::{apply_scissor, erase_pass};
use super::ScenePassExecutor;

#[path = "layer_ops/backdrop.rs"]
mod backdrop;

#[path = "layer_ops/end.rs"]
mod end;

/// Region pair carried through layer begin/composite.
pub(super) struct LayerRegions<'a> {
    pub region: &'a ResolvedRect,
    pub surface_region: &'a ResolvedRect,
    pub fresh: bool,
    pub cache: Option<LayerCache>,
}

/// Retained-cache identity carried by a layer begin.
#[derive(Clone, Copy)]
pub(super) struct LayerCache {
    pub id: riode::scene::command::LayerId,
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
    ) -> (bool, LayerTarget, bool) {
        let LayerRegions {
            region,
            surface_region,
            fresh,
            cache,
        } = regions;
        let needs_backdrop = Self::layer_needs_backdrop(paint);
        let target = Self::layer_target(region, region_sized, self.sw, self.sh);
        let slot = self.layers.stack.len();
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
                    id: cache.id,
                    revision: cache.revision,
                    scale_q16,
                    sw: target.width,
                    sh: target.height,
                    origin: target.origin,
                    src_origin_buf: &self.buffers.src_origin_buf,
                });
            Some(cache.id)
        });
        if cached.is_none() {
            self.ensure_layer_slot(slot, needs_backdrop, target);
        }
        self.trace_begin_layer(slot, needs_backdrop, region, surface_region);

        let backdrop = if needs_backdrop {
            self.copy_backdrop(enc_ptr, slot, region);
            Some(slot)
        } else {
            None
        };

        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop,
            target,
            cached,
        });
        (needs_backdrop, target, hit)
    }

    /// Framebuffer geometry for a layer target.
    ///
    /// A region-sized target covers the layer's device-space region; its
    /// origin is the region's floored top-left so shader positions subtract to
    /// texel space. Anything with a material/effect pass keeps surface
    /// coordinates, because those shaders sample with absolute positions.
    pub(super) fn layer_target(
        region: &ResolvedRect,
        region_sized: bool,
        sw: u32,
        sh: u32,
    ) -> LayerTarget {
        if !region_sized {
            return LayerTarget::surface(sw, sh);
        }
        let ox = region.x.floor().max(0.0);
        let oy = region.y.floor().max(0.0);
        let xe = (region.x + region.width).ceil().min(sw as f32);
        let ye = (region.y + region.height).ceil().min(sh as f32);
        LayerTarget {
            origin: Point::new(ox, oy),
            width: (xe - ox).max(1.0) as u32,
            height: (ye - oy).max(1.0) as u32,
        }
    }

    fn layer_needs_backdrop(paint: &LayerPaint) -> bool {
        let composite = paint
            .composite
            .as_ref()
            .is_some_and(|effect| effect.requires_backdrop());
        let underlay = paint
            .underlay
            .as_ref()
            .is_some_and(|material| material.stages().iter().any(|s| s.requires_backdrop()));
        let surface = paint
            .surface
            .as_ref()
            .is_some_and(|material| material.stages().iter().any(|s| s.requires_backdrop()));
        composite || underlay || surface
    }

    /// Content slots and backdrop snapshots live in separate pools, each
    /// indexed by depth. They used to share one pool (`depth` / `depth+1`),
    /// so a nested layer's content overwrote its parent's backdrop.
    fn ensure_layer_slot(&mut self, slot: usize, needs_backdrop: bool, target: LayerTarget) {
        let sw = target.width;
        let sh = target.height;
        self.layers.ensure_slot(FilterSlotSpec {
            device: &self.gpu.device,
            filter_layout: &self.pipes.filter_layout,
            slot,
            sw,
            sh,
            origin: target.origin,
            src_origin_buf: &self.buffers.src_origin_buf,
        });
        if needs_backdrop {
            // The snapshot keeps surface dimensions and origin: backdrop
            // effects sample it in absolute device coordinates, while the
            // content target may be region-sized.
            self.layers.ensure_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot,
                sw: self.sw,
                sh: self.sh,
                origin: Point::new(0.0, 0.0),
                src_origin_buf: &self.buffers.src_origin_buf,
            });
        }
    }

    pub(super) fn trace_begin_layer(
        &self,
        slot: usize,
        needs_backdrop: bool,
        region: &ResolvedRect,
        surface_region: &ResolvedRect,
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
            content: surface_region,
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
