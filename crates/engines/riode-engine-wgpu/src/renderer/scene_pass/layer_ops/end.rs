// Responsibility: Composites a closed layer target onto its parent.

use super::*;

impl ScenePassExecutor<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn execute_end_layer(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        runner: &MaterialRunner<'_>,
        kept: &mut Vec<wgpu::BindGroup>,
        scissor: &Option<ResolvedRect>,
        content: &ResolvedRect,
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
                content,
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
            let layer_slot = self
                .layers
                .content_slot(&open)
                .or_else(|| self.layers.pool.first())
                .expect("layer target");
            if paint.composite.as_ref().is_some_and(|e| !e.is_empty()) {
                // Use the snapshot this layer actually owns. Deriving it as
                // `slot + 1` let a nested layer overwrite the parent's copy.
                let capture_slot = open.backdrop.and_then(|bd_slot| self.layers.backdrop(bd_slot));
                let bd_view = capture_slot.map_or(&layer_slot.view, |slot| &slot.view);
                let capture_origin = capture_slot.map_or(child_target.origin, |slot| slot.origin);
                let capture_extent = capture_slot
                    .map_or((child_target.width, child_target.height), |slot| {
                        (slot.width, slot.height)
                    });
                runner
                    .draw_effect()
                    .materials(&mut *self.materials)
                    .pass(&mut p)
                    .kept(kept)
                    .region(content)
                    .src_view(&layer_slot.view)
                    .dst_view(bd_view)
                    .paint(paint)
                    .start(start)
                    .count(count)
                    .src_origin(child_target.origin)
                    .capture_origin(capture_origin)
                    .capture_extent(capture_extent)
                    .parent_ortho(parent_ortho)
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
}
