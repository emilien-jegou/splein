// Responsibility: Opens layer render targets and executes their WGPU composites.

use super::imports::*;

use super::layer_trace::{BackdropCopyTrace, BeginLayerTrace, CompositeTrace, TargetTrace};
use super::pass_state::{apply_scissor, erase_pass};
use super::ScenePassExecutor;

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
    pub(super) fn execute_begin_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        regions: LayerRegions<'_>,
        paint: &LayerPaint,
    ) -> bool {
        let LayerRegions {
            region,
            surface_region,
            fresh,
        } = regions;
        let needs_backdrop = Self::layer_needs_backdrop(paint);
        let slot = self.layers.stack.len();
        self.ensure_layer_slot(slot, needs_backdrop);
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
        self.layers.stack.push(OpenLayer { slot, backdrop });
        needs_backdrop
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
    fn ensure_layer_slot(&mut self, slot: usize, needs_backdrop: bool) {
        self.layers.ensure_slot(FilterSlotSpec {
            device: &self.gpu.device,
            filter_layout: &self.pipes.filter_layout,
            slot,
            sw: self.sw,
            sh: self.sh,
        });
        if needs_backdrop {
            self.layers.ensure_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot,
                sw: self.sw,
                sh: self.sh,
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

    /// Snapshots the whole parent target into the backdrop slot. The effect's
    /// output quad spans the viewport (`composite_output_bounds`), and its
    /// children can paint outside the node rect into the layer texture, so a
    /// region-clamped copy leaves sampled texels uninitialised. Both targets
    /// are full-size, so this copy is always in bounds.
    fn copy_backdrop(
        &self,
        enc_ptr: *mut wgpu::CommandEncoder,
        backdrop_slot: usize,
        region: &ResolvedRect,
    ) {
        let parent_tex = match self.layers.stack.last() {
            Some(layer) => &self.layers.pool[layer.slot].texture,
            None => &self.gpu.persistent,
        };
        let x = region.x.max(0.0).min(self.sw as f32) as u32;
        let y = region.y.max(0.0).min(self.sh as f32) as u32;
        let width = (region.width.max(0.0) as u32).min(self.sw.saturating_sub(x));
        let height = (region.height.max(0.0) as u32).min(self.sh.saturating_sub(y));
        if width == 0 || height == 0 {
            return;
        }
        if riode::runtime::frame_trace::enabled() {
            TargetTrace {
                layers: self.layers,
                persistent: &self.gpu.persistent,
                sw: self.sw,
                sh: self.sh,
            }
            .backdrop_copy(BackdropCopyTrace {
                slot: backdrop_slot,
                origin: (x, y),
                extent: (width, height),
                margin: 0.0,
            });
        }
        // SAFETY: `enc_ptr` is borrowed mutably for this call only; no other
        // encoder reference is live at this point.
        unsafe {
            (&mut *enc_ptr).copy_texture_to_texture(
                wgpu::ImageCopyTexture {
                    texture: parent_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyTexture {
                    texture: &self.layers.backdrops[backdrop_slot].texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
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
    ) -> Option<wgpu::RenderPass<'static>> {
        let open = self.layers.stack.pop()?;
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
            self.sw,
            self.sh,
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
                    .call();
            } else {
                p.set_pipeline(&self.pipes.composite_pipeline);
                p.set_bind_group(0, &self.buffers.ortho_bg, &[]);
                p.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
                p.set_bind_group(1, &layer_slot.composite_bg, &[]);
                p.draw(start..start + count, 0..1);
            }
        }
        // SAFETY: the pass is finished with before the encoder is reused.
        Some(unsafe { erase_pass(p) })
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
