use riode::foundation::ResolvedRect;

use crate::renderer::layers::OpenLayer;
use crate::renderer::material_runner::MaterialRunner;

use super::pass_state::{apply_scissor, erase_pass};
use super::ScenePassExecutor;

impl<'a> ScenePassExecutor<'a> {
    pub(super) fn execute_begin_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        region: &ResolvedRect,
        surface_region: &ResolvedRect,
        paint: &riode::foundation::LayerPaint,
    ) {
        let needs_bd = paint
            .composite
            .as_ref()
            .is_some_and(|e| e.requires_backdrop())
            || paint
                .underlay
                .as_ref()
                .is_some_and(|m| m.stages().iter().any(|s| s.requires_backdrop()))
            || paint
                .surface
                .as_ref()
                .is_some_and(|m| m.stages().iter().any(|s| s.requires_backdrop()));

        let slot = self.layers.stack.len();
        self.layers.ensure_slot(
            &self.gpu.device,
            &self.pipes.filter_layout,
            slot + 1,
            self.sw,
            self.sh,
        );

        if needs_bd {
            let parent_tex = match self.layers.stack.last() {
                Some(l) => &self.layers.pool[l.slot].texture,
                None => &self.gpu.persistent,
            };
            let bd_slot = slot + 1;
            let margin =
                crate::layer_geometry::effect_backdrop_margin(paint, surface_region, self.scale);
            let rx = (region.x - margin).max(0.0).floor() as u32;
            let ry = (region.y - margin).max(0.0).floor() as u32;
            let rw = (((region.x + region.width + margin).ceil() as u32).saturating_sub(rx))
                .min(self.sw.saturating_sub(rx))
                .max(1);
            let rh = (((region.y + region.height + margin).ceil() as u32).saturating_sub(ry))
                .min(self.sh.saturating_sub(ry))
                .max(1);

            unsafe {
                (&mut *enc_ptr).copy_texture_to_texture(
                    wgpu::ImageCopyTexture {
                        texture: parent_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: rx, y: ry, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::ImageCopyTexture {
                        texture: &self.layers.pool[bd_slot].texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: rx, y: ry, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: rw,
                        height: rh,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }

        if self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        self.layers.stack.push(OpenLayer { slot });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_end_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        runner: &MaterialRunner<'_>,
        kept: &mut Vec<wgpu::BindGroup>,
        scissor: &Option<ResolvedRect>,
        surface_region: &ResolvedRect,
        paint: &riode::foundation::LayerPaint,
        start: u32,
        count: u32,
    ) -> Option<wgpu::RenderPass<'static>> {
        let open = self.layers.stack.pop()?;
        let parent_view = self.layers.parent_view(&self.gpu.persistent_view);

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

        if apply_scissor(&mut p, scissor, self.sw, self.sh) {
            let layer_slot = &self.layers.pool[open.slot];
            if paint.composite.as_ref().is_some_and(|e| !e.is_empty()) {
                let bd_slot = open.slot + 1;
                let bd_view = if bd_slot < self.layers.pool.len() {
                    &self.layers.pool[bd_slot].view
                } else {
                    &layer_slot.view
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
        Some(unsafe { erase_pass(p) })
    }
}
