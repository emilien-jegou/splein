// Responsibility: Composites a closed layer target onto its parent.

use super::super::imports::{GpuPhase, LayerSlot};
use super::*;

#[path = "end/sources.rs"]
mod sources;
use sources::sources;

/// Everything one ended layer's composite draws with.
pub(crate) struct CompositeEnd<'a> {
    pub enc: *mut wgpu::CommandEncoder,
    pub runner: &'a MaterialRunner<'a>,
    pub scissor: &'a Option<ResolvedRect>,
    /// The layer's region: the node's box grown by the paint's outward reach.
    pub region: &'a ResolvedRect,
    /// The node's own box: the shape geometry resolves against it.
    pub content: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub start: u32,
    pub count: u32,
}

/// A finished layer: the pass the caller resumes in, and whether the composite actually
/// reached its target.
///
/// The second field exists because the keep path used to be unconditional. A composite can be
/// skipped without failing -- an empty scissor, a source-rect slot the ring could not hand out --
/// and retaining the target afterwards stamped a cache entry for pixels the layer never wrote,
/// which the next eight frames then restored over the card. `landed` is the one place that
/// difference is recorded, so the retention cannot be decided without it.
pub(crate) struct Ended<'a> {
    pub(crate) pass: wgpu::RenderPass<'a>,
    pub(crate) ortho: UniformSlot,
    pub(crate) landed: bool,
}

/// The plain composite's inputs: where it lands, what it reads, and which quad it draws.
struct PlainComposite<'a> {
    parent_ortho: UniformSlot,
    child: LayerTarget,
    layer: &'a LayerSlot,
    range: (u32, u32),
}

impl<'a> ScenePassExecutor<'a> {
    pub(crate) fn execute_end_layer(&mut self, end: CompositeEnd<'_>) -> Option<Ended<'a>> {
        let CompositeEnd {
            enc,
            runner,
            scissor,
            region,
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
        let (parent, parent_ortho) = self.composite_frame(&open, paint, content)?;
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
            // The composite had nothing on screen to cover: the pass closes empty, and the
            // layer counts as *not* landed so nothing retains the pixels it did not write.
            return Some(Ended {
                pass: erase_pass(p.take()?),
                ortho: parent_ortho,
                landed: false,
            });
        }
        let src = sources(self.layers, &open, child)?;
        // A layer whose mask cuts its content needs a *program* to land, not the plain blit: the
        // coverage is a stage of the composite, and the blit pipeline has none. That is the whole
        // difference between `Surface` (cut in the node's own surface stage) and `Content` (cut over
        // everything the layer produced, children included).
        let cuts_content = open.mask_cut == riode_core::scene::command::MaskCut::Content
            && paint.mask.as_ref().is_some_and(|mask| !mask.is_empty());
        if cuts_content
            || paint
                .composite
                .as_ref()
                .is_some_and(|effect| !effect.is_empty())
        {
            let (pass, chain_ortho) = composite_chain::run(
                self.layers,
                self.gpu,
                self.buffers,
                &mut *self.materials,
                enc,
                runner,
                p.take()?,
                CompositeChain {
                    region,
                    node: content,
                    scissor,
                    paint,
                    src_view: &src.layer.view,
                    capture_view: src.capture,
                    capture: src.rect,
                    start,
                    count,
                    child,
                    parent,
                    parent_ortho,
                    mask_cut: open.mask_cut,
                },
            )?;
            return Some(Ended {
                pass: erase_pass(pass),
                ortho: chain_ortho,
                landed: true,
            });
        }
        let landed = self.draw_plain_composite(
            p.as_mut()?,
            PlainComposite {
                parent_ortho,
                child,
                layer: src.layer,
                range: (start, count),
            },
        );
        let pass = p.take()?;
        Some(Ended {
            pass: erase_pass(pass),
            ortho: parent_ortho,
            landed,
        })
    }

    /// Composites a layer onto its parent with the plain pipeline: one quad, texel-exact or
    /// reconstructed.
    ///
    /// A layer materialised at a declared resolution (II.7.4) covers its region in fewer texels
    /// than device pixels, and the composite reconstructs it over that extent. At 1:1 the extent
    /// is zero, which selects the exact read the composite has always used.
    fn draw_plain_composite<'p>(
        &'p self,
        pass: &mut wgpu::RenderPass<'p>,
        quad: PlainComposite<'p>,
    ) -> bool {
        let PlainComposite {
            parent_ortho,
            child,
            layer,
            range: (start, count),
        } = quad;
        pass.set_pipeline(&self.pipes.composite_pipeline);
        pass.set_bind_group(0, &self.buffers.ortho_bg, &[parent_ortho.offset()]);
        pass.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
        let extent = if child.is_scaled() {
            (child.device_width, child.device_height)
        } else {
            (0.0, 0.0)
        };
        // No source-rect slot means no composite this frame: a quad with no source matrix reads
        // the wrong texels, which is a wrong picture rather than a missing one.
        let Ok(src_offset) = self.buffers.alloc_src_rect(child.origin, extent) else {
            return false;
        };
        pass.set_bind_group(1, &layer.composite_bg, &[src_offset.offset()]);
        encode_census::drawn(count, 1);
        pass.draw(start..start + count, 0..1);
        true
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
    ) -> Option<Ended<'a>> {
        encode_census::copy();
        let started = encode_census::timer();
        // SAFETY: `enc` is exclusively borrowed for this call; no pass is open here, because the
        // caller closes its pass before an `EndLayer` is executed.
        let encoder = unsafe { &mut *enc };
        // No entry means the layer was opened as a restore and its pixels are gone, so the pass the
        // caller expects cannot be opened on the parent: give up on the op rather than leave the
        // frame in a state the caller does not expect.
        let landed = self.layers.restore_composite(key, self.gpu, encoder)?;
        encode_census::record(started, encode_census::copy_sink);
        let parent = self.composite_parent();
        let ortho = self
            .buffers
            .alloc_ortho(parent.device_width, parent.device_height, parent.origin)
            .ok()?;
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
        Some(Ended {
            pass: erase_pass(begin),
            ortho,
            // The copy's own answer, not an assumption: a restore lands exactly when the copy
            // covered the region the frame needs, which the hit test proved before the body was
            // skipped. If they ever disagree the trace above says so and nothing is retained —
            // a hole is a defect, and stamping it as pixels is how it becomes eight frames of one.
            landed,
        })
    }

    /// Records that a layer's pixels have landed on the frame target.
    ///
    /// This is the write a shared capture has to survive: a card composited after another may
    /// only sample the earlier copy where that composite did not reach.
    fn note_surface_write(&mut self, target: LayerTarget) {
        // Device extent, not texels: what the composite wrote is a region of the *frame*, and a
        // node that declared a resolution (II.7.4) covers its region in fewer texels.
        self.capture.note_write(
            ResolvedRect::builder()
                .x(target.origin.x)
                .y(target.origin.y)
                .width(target.device_width)
                .height(target.device_height)
                .build(),
        );
    }

    /// The parent a composite lands on, and its ortho slot.
    fn composite_parent(&self) -> LayerTarget {
        self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        )
    }

    fn composite_frame(
        &mut self,
        open: &OpenLayer,
        paint: &LayerPaint,
        content: &ResolvedRect,
    ) -> Option<(LayerTarget, UniformSlot)> {
        let parent = self.composite_parent();
        // A composite target that cannot be placed has no ortho: the layer is left uncomposited
        // rather than drawn through the window's matrix into a smaller target.
        let ortho = self
            .buffers
            .alloc_ortho(parent.device_width, parent.device_height, parent.origin)
            .ok()?;
        // The plan decides the composite chain, as it does every other: the target each group
        // writes, and — from `open.backdrop` — the level its passes sample the snapshot at.
        let target = open.target;
        let ratio = open
            .backdrop
            .and_then(|slot| self.layers.backdrop(slot))
            .map_or(1.0, |slot| slot.resolution());
        let backdrop = Self::phase_lod(paint, GroupPhase::Composite, content, self.scale, ratio);
        let chain = self.plan.plan_chain(
            GroupPhase::Composite,
            paint,
            ResolvedRect::builder()
                .x(target.origin.x)
                .y(target.origin.y)
                .width(target.device_width)
                .height(target.device_height)
                .build(),
            backdrop,
        );
        // A composite chain of more than one group ping-pongs through the layer-sized pair;
        // size it before any layer view is borrowed.
        if chain.groups() > 1 {
            let depth = self.layers.stack.len();
            self.ensure_scratch(depth, target);
        }
        Some((parent, ortho))
    }
}
