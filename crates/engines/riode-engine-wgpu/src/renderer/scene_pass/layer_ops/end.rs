// Responsibility: Composites a closed layer target onto its parent.

use super::*;
use super::super::imports::GpuPhase;

/// Everything one ended layer's composite draws with.
pub(crate) struct CompositeEnd<'a> {
    pub enc: *mut wgpu::CommandEncoder,
    pub runner: &'a MaterialRunner<'a>,
    pub scissor: &'a Option<ResolvedRect>,
    pub content: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub start: u32,
    pub count: u32,
}

/// The layer content a composite reads, and the capture it samples.
struct CompositeSources<'a> {
    layer: &'a crate::renderer::layers::LayerSlot,
    capture: &'a wgpu::TextureView,
    rect: CaptureRect,
}

/// A `&LayerPool`-shaped helper rather than a method: the composite draws with the layer
/// pool's views *and* with `&mut materials`, and borrowing the executor whole would alias.
fn sources<'a>(layers: &'a LayerPool, open: &OpenLayer, child: LayerTarget) -> Option<CompositeSources<'a>> {
    let layer = layers.content_slot(open).or_else(|| layers.pool.first())?;
    // Use the snapshot this layer actually owns. Deriving it as `slot + 1` let a
    // nested layer overwrite the parent's copy.
    let capture = open.backdrop.and_then(|slot| layers.backdrop(slot));
    Some(CompositeSources {
        layer,
        capture: capture.map_or(&layer.view, |slot| &slot.view),
        // Device space in both arms: the child's own extent when it holds no snapshot, the
        // snapshot's when it does -- a snapshot of a resolved parent covers its rect in fewer
        // texels, and what a pass needs is the rect.
        rect: capture.map_or_else(
            || CaptureRect {
                origin: child.origin,
                extent: (child.device_width as u32, child.device_height as u32),
                ratio: child.resolution(),
            },
            |slot| CaptureRect {
                origin: slot.origin,
                extent: (slot.device_extent.0 as u32, slot.device_extent.1 as u32),
                ratio: slot.resolution(),
            },
        ),
    })
}

/// The plain composite's inputs: where it lands, what it reads, and which quad it draws.
struct PlainComposite<'a> {
    parent_ortho: u32,
    child: LayerTarget,
    layer: &'a crate::renderer::layers::LayerSlot,
    range: (u32, u32),
}

impl<'a> ScenePassExecutor<'a> {
    pub(crate) fn execute_end_layer(
        &mut self,
        end: CompositeEnd<'_>,
    ) -> Option<(wgpu::RenderPass<'a>, u32)> {
        let CompositeEnd {
            enc,
            runner,
            scissor,
            content,
            paint,
            start,
            count,
        } = end;
        let open = self.layers.stack.pop()?;
        if self.record {
            self.plan.record_layer_end(self.layers.stack.len());
        }
        let child = open.target;
        if self.layers.stack.is_empty() {
            self.note_surface_write(child);
        }
        if let Some(key) = open.retained_composite {
            return self.restore_retained_composite(enc, key);
        }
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
        let (parent, parent_ortho) = self.composite_frame(&open, paint)?;
        let parent_view = self.layers.parent_view(&self.gpu.persistent_view);
        let started = encode_census::timer();
        encode_census::composite_pass();
        // SAFETY: `enc` is exclusively borrowed for this call; the pass is closed before the
        // encoder is touched again, so it cannot outlive it.
        let begin = unsafe {
            (&mut *enc).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: parent_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: self.gpu.timing.marks(GpuPhase::Composite),
                multiview_mask: None,
            })
        };
        let mut p = Some(erase_pass(begin));
        encode_census::record(started, encode_census::composite_sink);
        let open_scissor = apply_scissor(
            p.as_mut()?,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            parent,
        );
        if !open_scissor {
            return Some((erase_pass(p.take()?), parent_ortho));
        }
        let src = sources(self.layers, &open, child)?;
        if paint.composite.as_ref().is_some_and(|effect| !effect.is_empty()) {
            let (pass, chain_ortho) = composite_chain::run(
                self.layers,
                self.gpu,
                self.buffers,
                &mut *self.materials,
                enc,
                runner,
                p.take()?,
                CompositeChain {
                    region: content,
                    paint,
                    src_view: &src.layer.view,
                    capture_view: src.capture,
                    capture: src.rect,
                    start,
                    count,
                    child,
                    parent,
                    parent_ortho,
                },
            )?;
            return Some((erase_pass(pass), chain_ortho));
        }
        self.draw_plain_composite(
            p.as_mut()?,
            PlainComposite {
                parent_ortho,
                child,
                layer: src.layer,
                range: (start, count),
            },
        );
        let pass = p.take()?;
        Some((erase_pass(pass), parent_ortho))
    }

    /// Composites a layer onto its parent with the plain pipeline: one quad, texel-exact or
    /// reconstructed.
    ///
    /// A layer materialised at a declared resolution (II.7.4) covers its region in fewer texels
    /// than device pixels, and the composite reconstructs it over that extent. At 1:1 the extent
    /// is zero, which selects the exact read the composite has always used.
    fn draw_plain_composite<'p>(&'p self, pass: &mut wgpu::RenderPass<'p>, quad: PlainComposite<'p>) {
        let PlainComposite {
            parent_ortho,
            child,
            layer,
            range: (start, count),
        } = quad;
        pass.set_pipeline(&self.pipes.composite_pipeline);
        pass.set_bind_group(0, &self.buffers.ortho_bg, &[parent_ortho]);
        pass.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
        let extent = if child.is_scaled() {
            (child.device_width, child.device_height)
        } else {
            (0.0, 0.0)
        };
        let src_offset = self.buffers.alloc_src_rect(child.origin, extent).unwrap_or(0);
        pass.set_bind_group(1, &layer.composite_bg, &[src_offset]);
        encode_census::draw();
        pass.draw(start..start + count, 0..1);
    }

    /// Shows a layer's retained composite instead of compositing it again.
    ///
    /// Nothing draws: the stored pixels *are* the frame target's pixels for this layer's rect,
    /// effect included, so putting them back is a texture copy. Then the pass the caller expects
    /// is opened on the parent, exactly as a composited layer would leave it.
    fn restore_retained_composite(
        &mut self,
        enc: *mut wgpu::CommandEncoder,
        key: LayerKey,
    ) -> Option<(wgpu::RenderPass<'a>, u32)> {
        encode_census::copy();
        let started = encode_census::timer();
        // SAFETY: `enc` is exclusively borrowed for this call; no pass is open here, because the
        // caller closes its pass before an `EndLayer` is executed.
        let encoder = unsafe { &mut *enc };
        if !self.layers.restore_composite(key, self.gpu, encoder) {
            return None;
        }
        encode_census::record(started, encode_census::copy_sink);
        let parent = self.composite_parent();
        let ortho = self
            .buffers
            .alloc_ortho(parent.device_width, parent.device_height, parent.origin)?;
        let view = self.layers.parent_view(&self.gpu.persistent_view);
        // SAFETY: one pass, finished with before the encoder is touched again.
        let begin = unsafe {
            (&mut *enc).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-retained-restore"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: self.gpu.timing.marks(GpuPhase::Restore),
                multiview_mask: None,
            })
        };
        Some((erase_pass(begin), ortho))
    }

    /// Records that a layer's pixels have landed on the frame target.
    ///
    /// This is the write a shared capture has to survive: a card composited after another may
    /// only sample the earlier copy where that composite did not reach.
    fn note_surface_write(&mut self, target: LayerTarget) {
        // Device extent, not texels: what the composite wrote is a region of the *frame*, and a
        // node that declared a resolution (II.7.4) covers its region in fewer texels.
        self.capture.note_write(ResolvedRect::new(
            target.origin.x,
            target.origin.y,
            target.device_width,
            target.device_height,
        ));
    }

    /// The parent a composite lands on, and its ortho slot.
    fn composite_parent(&self) -> LayerTarget {
        self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        )
    }

    fn composite_frame(&mut self, open: &OpenLayer, paint: &LayerPaint) -> Option<(LayerTarget, u32)> {
        let parent = self.composite_parent();
        let ortho = self
            .buffers
            .alloc_ortho(parent.device_width, parent.device_height, parent.origin)
            .unwrap_or(0);
        // A composite chain of more than one group ping-pongs through the layer-sized pair;
        // size it before any layer view is borrowed.
        let groups = riode_primitives::group_count(paint, GroupPhase::Composite);
        if groups > 1 {
            let depth = self.layers.stack.len();
            self.ensure_scratch(depth, open.target);
        }
        if self.record {
            let passes = riode_primitives::group_pass_counts(paint, GroupPhase::Composite);
            let target = open.target;
            self.plan.record_chain(ChainRecord {
                phase: GroupPhase::Composite,
                passes: &passes,
                region: &ResolvedRect::new(
                    target.origin.x,
                    target.origin.y,
                    target.device_width,
                    target.device_height,
                ),
            });
        }
        Some((parent, ortho))
    }
}
