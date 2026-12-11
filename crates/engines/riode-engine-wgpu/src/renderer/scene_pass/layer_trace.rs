// Responsibility: Reports WGPU render-target routing and dimensions for isolated layers.

use super::imports::*;

pub(super) struct TargetTrace<'a> {
    pub layers: &'a LayerPool,
    pub persistent: &'a wgpu::Texture,
    pub sw: u32,
    pub sh: u32,
}

pub(super) struct BeginLayerTrace<'a> {
    pub slot: usize,
    pub needs_backdrop: bool,
    pub region: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
}

pub(super) struct BackdropCopyTrace {
    pub slot: usize,
    pub origin: (u32, u32),
    pub extent: (u32, u32),
    pub margin: f32,
}

pub(super) struct CompositeTrace<'a> {
    pub source_slot: usize,
    pub backdrop_slot: Option<usize>,
    pub paint: &'a LayerPaint,
    pub scissor: &'a Option<ResolvedRect>,
    pub content: &'a ResolvedRect,
    pub vertices: (u32, u32),
}

impl TargetTrace<'_> {
    fn texture(&self, slot: Option<usize>) -> &wgpu::Texture {
        slot.and_then(|slot| self.layers.pool.get(slot))
            .map_or(self.persistent, |layer| &layer.texture)
    }

    fn size(&self, slot: Option<usize>) -> wgpu::Extent3d {
        self.texture(slot).size()
    }

    pub(super) fn begin(&self, trace: BeginLayerTrace<'_>) {
        let parent_slot = self.layers.stack.last().map(|layer| layer.slot);
        let parent_size = self.size(parent_slot);
        let target_size = self.size(Some(trace.slot));
        riode_core::runtime::frame_trace::event(
            "raster.target",
            format_args!(
                "phase=begin parent={parent_slot:?} parent_size={}x{} layer={} layer_size={}x{} backdrop={} region={:?} content={:?}",
                parent_size.width,
                parent_size.height,
                trace.slot,
                target_size.width,
                target_size.height,
                trace.needs_backdrop,
                trace.region,
                trace.content,
            ),
        );
    }

    pub(super) fn backdrop_copy(&self, trace: BackdropCopyTrace) {
        let parent_slot = self.layers.stack.last().map(|layer| layer.slot);
        let parent_size = self.size(parent_slot);
        let backdrop_size = self.size(Some(trace.slot));
        riode_core::runtime::frame_trace::event(
            "raster.target",
            format_args!(
                "phase=backdrop-copy parent={parent_slot:?} backdrop_layer={} parent_size={}x{} backdrop_size={}x{} origin={:?} extent={:?} margin={}",
                trace.slot,
                parent_size.width,
                parent_size.height,
                backdrop_size.width,
                backdrop_size.height,
                trace.origin,
                trace.extent,
                trace.margin,
            ),
        );
    }

    pub(super) fn composite(&self, trace: CompositeTrace<'_>) {
        let parent_slot = self.layers.stack.last().map(|layer| layer.slot);
        let source_size = self.size(Some(trace.source_slot));
        let parent_size = self.size(parent_slot);
        let sampled_backdrop_slot = trace
            .backdrop_slot
            .filter(|slot| self.layers.backdrop(*slot).is_some());
        let backdrop_size = sampled_backdrop_slot
            .and_then(|slot| self.layers.backdrop(slot))
            .map(|slot| slot.texture.size());
        let composite = trace
            .paint
            .composite
            .as_ref()
            .is_some_and(|effect| !effect.is_empty());
        let needs_backdrop = trace
            .paint
            .composite
            .as_ref()
            .is_some_and(|effect| effect.reads_backdrop());
        let pixels =
            super::pass_state::scissor_rect(trace.scissor, LayerTarget::surface(self.sw, self.sh));
        riode_core::runtime::frame_trace::event(
            "raster.target",
            format_args!(
                "phase=composite source_layer={} source_size={}x{} parent={parent_slot:?} parent_size={}x{} backdrop_layer={sampled_backdrop_slot:?} backdrop_size={backdrop_size:?} composite={composite} needs_backdrop={needs_backdrop} scissor={pixels:?} content={:?} vertices={:?}",
                trace.source_slot,
                source_size.width,
                source_size.height,
                parent_size.width,
                parent_size.height,
                trace.content,
                trace.vertices,
            ),
        );
    }
}
