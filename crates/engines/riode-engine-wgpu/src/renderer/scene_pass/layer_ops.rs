// Responsibility: Opens layer render targets and executes their WGPU composites.

use super::imports::*;

use super::layer_trace::{BeginLayerTrace, CompositeTrace, TargetTrace};
use super::pass_state::{apply_scissor, erase_pass};
use super::ScenePassExecutor;

#[path = "layer_ops/backdrop.rs"]
mod backdrop;

/// Region pair carried through layer begin/composite.
pub(super) struct LayerRegions<'a> {
    pub region: &'a ResolvedRect,
    pub surface_region: &'a ResolvedRect,
    pub fresh: bool,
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
    ) -> (bool, LayerTarget) {
        let LayerRegions {
            region,
            surface_region,
            fresh,
        } = regions;
        let needs_backdrop = Self::layer_needs_backdrop(paint);
        let target = Self::layer_target(region, region_sized, self.sw, self.sh);
        let slot = self.layers.stack.len();
        self.ensure_layer_slot(slot, needs_backdrop, target);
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
        });
        (needs_backdrop, target)
    }

    /// Framebuffer geometry for a layer target.
    ///
    /// A region-sized target covers the layer's device-space region; its
    /// origin is the region's floored top-left so shader positions subtract to
    /// texel space. Anything with a material/effect pass keeps surface
    /// coordinates, because those shaders sample with absolute positions.
    fn layer_target(region: &ResolvedRect, region_sized: bool, sw: u32, sh: u32) -> LayerTarget {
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
            self.layers.ensure_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot,
                sw,
                sh,
                origin: target.origin,
                src_origin_buf: &self.buffers.src_origin_buf,
            });
        }
    }

    fn trace_begin_layer(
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_end_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        runner: &MaterialRunner<'_>,
        kept: &mut Vec<wgpu::BindGroup>,
        scissor: &Option<ResolvedRect>,
        surface_region: &ResolvedRect,
        paint: &LayerPaint,
        start: u32,
        count: u32,
    ) -> Option<(wgpu::RenderPass<'static>, u32)> {
        let open = self.layers.stack.pop()?;
        let child_target = open.target;
        self.trace_composite(
            &open,
            paint,
            CompositeRange {
                scissor,
                content: surface_region,
                start,
                count,
            },
        );
        let parent_target = self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        );
        let parent_ortho = self
            .buffers
            .alloc_ortho(
                parent_target.width,
                parent_target.height,
                parent_target.origin,
            )
            .unwrap_or(0);
        let parent_view = self.layers.parent_view(&self.gpu.persistent_view);

        // SAFETY: `enc_ptr` is exclusively borrowed for this call; the returned
        // pass keeps the encoder alive by construction.
        let mut p = unsafe {
            (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: parent_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            })
        };

        if apply_scissor(
            &mut p,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            parent_target,
        ) {
            let layer_slot = &self.layers.pool[open.slot];
            if paint.composite.as_ref().is_some_and(|e| !e.is_empty()) {
                // Use the snapshot this layer actually owns. Deriving it as
                // `slot + 1` let a nested layer overwrite the parent's copy.
                let bd_view = match open.backdrop {
                    Some(bd_slot) => self
                        .layers
                        .backdrop(bd_slot)
                        .map_or(&layer_slot.view, |slot| &slot.view),
                    None => &layer_slot.view,
                };
                runner
                    .draw_effect()
                    .materials(&mut *self.materials)
                    .pass(&mut p)
                    .kept(kept)
                    .region(surface_region)
                    .src_view(&layer_slot.view)
                    .dst_view(bd_view)
                    .paint(paint)
                    .start(start)
                    .count(count)
                    .src_origin(child_target.origin)
                    .call();
            } else {
                p.set_pipeline(&self.pipes.composite_pipeline);
                p.set_bind_group(0, &self.buffers.ortho_bg, &[parent_ortho]);
                p.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
                let src_offset = self
                    .buffers
                    .alloc_src_origin(child_target.origin)
                    .unwrap_or(0);
                p.set_bind_group(1, &layer_slot.composite_bg, &[src_offset]);
                p.draw(start..start + count, 0..1);
            }
        }
        // SAFETY: the pass is finished with before the encoder is reused.
        Some((unsafe { erase_pass(p) }, parent_ortho))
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
