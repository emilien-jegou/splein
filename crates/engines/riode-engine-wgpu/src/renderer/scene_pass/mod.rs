// Responsibility: Executes ordered scene operations through WGPU render passes.

mod imports {
    pub(super) use crate::command::{Batch, LayerKey, Op, Placement};
    pub(super) use crate::compose::Fusion;
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::glyph::atlas::GlyphAtlas;
    pub(super) use crate::glyph::Ink;
    pub(super) use crate::material_pipeline::MaterialPipelineCache;
    pub(super) use crate::pipeline::{GlyphVertex, Pipelines, RectVertex};
    pub(super) use crate::renderer::buffers::{StagingBuffers, UniformSlot};
    pub(super) use crate::renderer::encode_census;
    pub(super) use crate::renderer::gpu_time::GpuPhase;
    pub(super) use crate::renderer::graph::{
        BackdropRead, Format, FramePlan, ResourceId, ResourceSpec, Role, Target,
    };
    pub(super) use crate::renderer::layers::{
        retained_extent, FilterSlotSpec, LayerPool, LayerSlot, LayerTarget, MipBindings, OpenLayer,
        RetainComposite, RetainedKey,
    };
    pub(super) use crate::renderer::material_runner::{
        Capture, CaptureRect, MaterialRunner, SurfaceDraw,
    };
    pub(super) use crate::texel::{self, Rounding};
    pub(super) use riode_core::foundation::{
        Geo, LayerPaint, Outsets, Point, Resample, ResolvedRect,
    };
}

use self::imports::*;
use tracing::instrument;
#[path = "layer_ops/capture_plan.rs"]
mod capture_plan;
#[path = "layer_ops/capture_share.rs"]
mod capture_share;
mod chain;
mod chain_pass;
mod layer_ops;

pub(crate) use layer_ops::CAPTURE_CLASS;
mod layer_trace;
mod pass_state;
mod trace;
pub(crate) use capture_plan::CapturePlan;
pub(crate) use capture_share::CaptureShare;
use chain::{BundleDraw, PhaseDraw};
use layer_ops::{CompositeEnd, LayerCache, LayerRegions, RetainedBegin};
use pass_state::{
    apply_bind_group_cached, apply_pipeline_cached, apply_scissor_cached, erase_pass, ScissorState,
};
use trace::trace_op;

/// The capture the currently open layer holds, for a group that samples its parent.
///
/// A capture only exists inside an isolated layer, so the innermost open layer's backdrop is
/// the only one a draw running now can read. `None` at the root, or on a layer that opened no
/// snapshot: the material path then binds a transparent 1x1 in its place.
fn capture_of(layers: &LayerPool) -> Option<Capture<'_>> {
    let slot = layers.stack.last()?.backdrop?;
    let backdrop = layers.backdrop(slot)?;
    Some(Capture {
        view: &backdrop.view,
        // The *device* rect, not the texel count: a capture under a parent that declared a
        // resolution holds fewer texels than it covers, and `capture_uv` divides by what it
        // covers.
        rect: CaptureRect {
            origin: backdrop.origin,
            extent: (
                texel::offset(backdrop.device_extent.0, Rounding::Ceil),
                texel::offset(backdrop.device_extent.1, Rounding::Ceil),
            ),
            ratio: backdrop.resolution(),
        },
    })
}

fn begin_scene_pass<'a>(
    enc_ptr: *mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    ortho_offset: UniformSlot,
    marks: Option<wgpu::RenderPassTimestampWrites<'a>>,
) -> DrawState<'a> {
    encode_census::pass();
    // SAFETY: `enc_ptr` is exclusively borrowed; the pass ends before the
    // encoder is touched again.
    let init_pass = unsafe {
        (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("riode-wgpu-scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: marks,
            multiview_mask: None,
        })
    };
    let pass = erase_pass(init_pass);
    DrawState {
        pass: Some(pass),
        scissor: None,
        pipeline: None,
        group0: None,
        group1: None,
        ortho_offset,
        closing: None,
    }
}

/// What the frame's plan says about this layer's capture, if it may be shared.
#[derive(Clone, Copy)]
pub(crate) struct CaptureJoin {
    /// The union rect the group's first member copies: every member's capture is inside it.
    pub(crate) rect: ResolvedRect,
}

struct LayerBegin<'a> {
    enc_ptr: *mut wgpu::CommandEncoder,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    paint: &'a LayerPaint,
    /// What this layer's mask is cut against, from the `BeginLayer` that produced it.
    mask_cut: riode_core::scene::command::MaskCut,
    fresh: bool,
    clear_start: u32,
    clear_count: u32,
    /// Allocate a `region`-sized target instead of a surface-sized one.
    region_sized: bool,
    /// Resolution this layer is materialised at, already decided (II.7.4).
    resolution: f32,
    /// Retained-cache identity when the layer may be reused.
    cache: Option<LayerCache>,
    /// The capture this layer shares with its neighbours, when the frame's ops allow it.
    capture: Option<CaptureJoin>,
}

/// Inputs for a possible retained-layer hit at begin.
struct LayerCacheHit<'a> {
    cache: Option<LayerCache>,
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    fresh: bool,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
    region_sized: bool,
    /// The paint, because whether it may be kept as *content* is a property of the passes: a
    /// backdrop reader cannot be, and asking here is what makes that a condition rather than an
    /// invariant three functions away.
    paint: &'a LayerPaint,
    /// The cut this layer's mask makes, so a content hit still composites it where the tree said.
    mask_cut: riode_core::scene::command::MaskCut,
}

/// Inputs for either retained path at begin: content first, then composite.
struct RetainedHit<'a> {
    cache: Option<LayerCache>,
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    fresh: bool,
    region_sized: bool,
    paint: &'a LayerPaint,
    mask_cut: riode_core::scene::command::MaskCut,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
}

struct OverlayOp<'a> {
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    paint: &'a LayerPaint,
    scissor: &'a Option<ResolvedRect>,
}

/// A direct surface stamp: `region` is the coverage quad, `content` the box
/// the shape geometry resolves against (they differ by the paint outsets).
struct SurfaceOp<'a> {
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    paint: &'a LayerPaint,
    scissor: Option<ResolvedRect>,
    /// The boxes the planner folded into this op; empty on the ordinary single-stamp path.
    rest: &'a [Placement],
}

struct DrawState<'a> {
    pass: Option<wgpu::RenderPass<'a>>,
    scissor: Option<(u32, u32, u32, u32)>,
    pipeline: Option<*const wgpu::RenderPipeline>,
    group0: Option<*const wgpu::BindGroup>,
    group1: Option<*const wgpu::BindGroup>,
    /// Dynamic-offset slot of the current target's ortho uniform.
    ortho_offset: UniformSlot,
    /// Which census region the open pass's teardown belongs to.
    ///
    /// Ending a pass is where wgpu does the work — the pass is recorded into a command list
    /// and only becomes HAL commands when it is dropped — so a timer around "begin a pass"
    /// measures the cheap half. Every pass is dated at its own sink and charged when it closes.
    closing: Option<fn(&mut encode_census::EncodeCensus) -> &mut u64>,
}

impl<'a> DrawState<'a> {
    /// Ends the open pass, charging its teardown to the region that opened it.
    fn close(&mut self) {
        let started = encode_census::timer();
        drop(self.pass.take());
        if let (Some(started), Some(sink)) = (started, self.closing) {
            encode_census::record(Some(started), sink);
        }
        self.closing = None;
    }

    fn reset_caches(&mut self) {
        self.scissor = None;
        self.pipeline = None;
        self.group0 = None;
        self.group1 = None;
    }
}

impl<'a> ScenePassExecutor<'a> {
    fn begin_layer(
        &mut self,
        state: &mut DrawState<'a>,
        begin: LayerBegin<'_>,
        runner: &MaterialRunner<'_>,
    ) -> bool {
        let LayerBegin {
            enc_ptr,
            root_layer_regions,
            region,
            content,
            paint,
            mask_cut,
            fresh,
            clear_start,
            clear_count,
            region_sized,
            resolution,
            cache,
            capture,
        } = begin;
        // A retained hit leaves the parent pass open; `EndLayer` composites the cached texture.
        if self.begin_retained(RetainedHit {
            cache,
            region,
            content,
            fresh,
            region_sized,
            paint,
            mask_cut,
            root_layer_regions,
        }) {
            return true;
        }
        state.close();
        state.reset_caches();
        let (target, hit) = self.execute_begin_layer(
            enc_ptr,
            root_layer_regions,
            LayerRegions {
                region,
                content,
                fresh,
                cache,
            },
            paint,
            mask_cut,
            region_sized,
            resolution,
            capture,
        );
        if hit {
            // Retained by the executor rather than by the probe above; same consequence.
            return true;
        }
        let Some(layer_view) = self
            .layers
            .stack
            .last()
            .and_then(|open| self.layers.layer_view(open))
        else {
            // No content target for the layer this op opened: skip its body
            // rather than abort the frame; its EndLayer composites an empty one.
            tracing::debug!("riode-wgpu: layer opened without a content target; body skipped");
            return true;
        };
        let Some(ortho) = self.layer_ortho(&target) else {
            return true;
        };
        state.ortho_offset = ortho;
        let started = encode_census::timer();
        encode_census::layer_pass();
        // SAFETY: exclusive access to `enc_ptr` for this pass.
        let mut p = unsafe {
            (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-layer"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: layer_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: self.gpu.timing.marks(GpuPhase::Layer),
                multiview_mask: None,
            })
        };
        // Every layer target is cleared, backdrop readers included: the
        // snapshot the composite samples lives in its own texture, so a
        // backdrop layer's content starts empty like any other. Skipping the
        // clear here left last frame's content under this frame's, and the
        // composite accumulated it (text darkening, backdrop-reading layers turning opaque).
        if clear_count > 0 {
            self.clear_layer(&mut p, &target, ortho, (clear_start, clear_count));
        }
        state.pass = Some(erase_pass(p));
        state.closing = Some(encode_census::layer_open_sink);
        encode_census::record(started, encode_census::layer_open_sink);
        state.reset_caches();
        // The clear ran, so the target is this layer's from here on.
        if let Some(open) = self.layers.stack.last_mut() {
            open.opened = true;
        }
        if paint.shape.is_some() || paint.surface.is_some() || paint.underlay.is_some() {
            self.draw_bundle(
                state,
                enc_ptr,
                runner,
                BundleDraw {
                    region,
                    content,
                    paint,
                    scissor: Some(*region),
                    // A layer's own bundle is one stamp: the lane is the planner's, and a layer
                    // is a barrier it never groups across.
                    rest: &[],
                    mask_cut,
                },
            );
        }
        false
    }

    /// Clears an open layer target over its full extent, before its body draws.
    /// The ortho slot a layer target draws through, or `None` when this frame's ring is out.
    ///
    /// A target with no slot is not drawn in window coordinates: it is not drawn at all. The ring is
    /// a per-frame budget, and the alternative binds slot 0 — the *surface's* matrix — into a
    /// smaller target, which reads as broken geometry rather than a skipped layer.
    fn layer_ortho(&self, target: &LayerTarget) -> Option<UniformSlot> {
        match self
            .buffers
            .alloc_ortho(target.device_width, target.device_height, target.origin)
        {
            Ok(slot) => Some(slot),
            Err(_) => {
                tracing::debug!("riode-wgpu: ortho ring is out; this layer body is skipped");
                None
            }
        }
    }

    fn clear_layer(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: &LayerTarget,
        ortho: UniformSlot,
        range: (u32, u32),
    ) {
        let (start, count) = range;
        pass.set_scissor_rect(0, 0, target.width, target.height);
        pass.set_pipeline(&self.pipes.rect_replace_pipeline);
        pass.set_bind_group(0, &self.buffers.ortho_bg, &[ortho.offset()]);
        pass.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
        pass.draw(start..start + count, 0..1);
    }

    /// Either retained path for a layer: its content, or its finished composite.
    ///
    /// Tried before anything opens a target, because both answers are "do not open one".
    fn begin_retained(&mut self, hit: RetainedHit<'_>) -> bool {
        let RetainedHit {
            cache,
            region,
            content,
            fresh,
            region_sized,
            paint,
            mask_cut,
            root_layer_regions,
        } = hit;
        if self.begin_cached_layer(LayerCacheHit {
            cache,
            region,
            mask_cut,
            content,
            fresh,
            root_layer_regions,
            region_sized,
            paint,
        }) {
            return true;
        }
        self.begin_retained_composite(RetainedBegin {
            cache,
            region,
            content,
            fresh,
            region_sized,
            paint,
            mask_cut,
            root_layer_regions,
        })
    }

    fn begin_cached_layer(&mut self, hit: LayerCacheHit<'_>) -> bool {
        let LayerCacheHit {
            cache,
            region,
            content,
            fresh,
            root_layer_regions,
            region_sized,
            paint,
            mask_cut,
        } = hit;
        let Some(cache) = cache else {
            return false;
        };
        // A layer the passes sample the parent for cannot be kept as *content*: its capture and its
        // effect both run at `EndLayer`, so the pixels a reader could be given back are the finished
        // composite, never the layer's own texels. `sink.rs` marks such a layer `cacheable` for that
        // reason. Refusing here rather than by the absence of an entry in `cached` is the difference
        // between correct by construction and correct by nobody having written one yet — a content
        // hit for a reader composites with no capture at all, which is a card that keeps its text
        // and loses its glass.
        if paint.reads_backdrop() {
            return false;
        }
        // A layer that declares a resolution is never cached (see `begin_layer_op`), so this path
        // only ever sees device resolution.
        let target = Self::layer_target(region, region_sized, self.sw, self.sh, 1.0);
        let scale_q16 = texel::q16(crate::glyph::quantize_raster_scale(self.scale));
        if !self.layers.cached_hit(
            cache.key,
            cache.revision,
            scale_q16,
            target.width,
            target.height,
            self.reference,
        ) {
            return false;
        }
        // The content is unchanged, not the position: a layer that scrolled is exactly the case
        // this cache exists for, and its texels land wherever this frame's region is.
        self.layers.place_cached(
            cache.key,
            target.origin,
            (target.device_width, target.device_height),
        );
        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        // A retained layer owns its texture, so the number it carries is its depth, not a slot.
        let slot = self.layers.stack.len();
        self.trace_begin_layer(slot, false, region, content);
        if self.record {
            self.plan.record_layer(
                slot,
                ResourceSpec {
                    role: Role::Target,
                    width: target.width,
                    height: target.height,
                    format: Format::Rgba16Float,
                    mips: 0,
                },
                None,
            );
        }
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop: None,
            target,
            mask_cut,
            cached: Some(cache.key),
            retained_composite: None,
            keep: None,
            // A retained content hit composites the cached texture: this layer lands.
            opened: true,
        });
        true
    }

    /// Target of the pass currently open (surface when no layer is open).
    fn current_target(&self) -> LayerTarget {
        self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        )
    }

    fn trace(&self, state: &DrawState<'a>, index: usize, op: &Op) {
        if !riode_core::runtime::frame_trace::enabled() {
            return;
        }
        trace_op(
            index,
            op,
            trace::RasterTrace {
                sw: self.sw,
                sh: self.sh,
                active_layer: self.layers.stack.last().map(|layer| layer.slot),
                next_layer: self.layers.stack.len(),
                applied_scissor: state.scissor,
                rect_vertices: &self.batch.rect_verts,
                glyph_vertices: &self.batch.glyph_verts,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn end_layer(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        scissor: &Option<ResolvedRect>,
        region: &ResolvedRect,
        content: &ResolvedRect,
        paint: &LayerPaint,
        start: u32,
        count: u32,
        runner: &MaterialRunner<'_>,
    ) {
        // A layer whose body never opened holds a pooled texture it did not write, because the
        // clear that makes a target this layer's lives inside the pass that failed to open.
        // Compositing it puts another card's pixels on the parent, so nothing is composited --
        // the layer costs its frame and no more. This is the one decision that needs to be
        // made before anything is drawn, so it is made first.
        if self.layers.stack.last().is_some_and(|layer| !layer.opened) {
            state.close();
            self.layers.stack.pop();
            if self.record {
                self.plan.record_layer_end(self.layers.stack.len());
            }
            tracing::debug!("riode-wgpu: layer target never drawn into; composite skipped");
            self.reopen_parent(state, enc_ptr);
            state.reset_caches();
            return;
        }
        if paint
            .after_children
            .as_ref()
            .is_some_and(|phase| !phase.is_empty())
        {
            self.draw_phase(
                state,
                enc_ptr,
                runner,
                PhaseDraw {
                    region,
                    content: Some(content),
                    paint,
                    phase: crate::compose::GroupPhase::Overlay,
                    scissor: Some(*region),
                    stage_geo: None,
                    mask_cut: riode_core::scene::command::MaskCut::Surface,
                    // An overlay is the layer's own stamped phase: the planner's batches are
                    // surfaces, so a chain never carries one.
                    rest: &[],
                },
            );
        }
        let keep = self
            .layers
            .stack
            .last()
            .and_then(|layer| layer.keep.clone());
        // A layer showing a retained composite writes pixels, but not new ones: it puts back what
        // the frame would have shown anyway, so nothing under it became stale.
        let restoring = self
            .layers
            .stack
            .last()
            .is_some_and(|layer| layer.retained_composite.is_some());
        state.close();
        let ended = self.execute_end_layer(CompositeEnd {
            enc: enc_ptr,
            runner,
            scissor,
            region,
            content,
            paint,
            start,
            count,
        });
        // Whether the composite reached its target, as opposed to being skipped or failing.
        // Retaining is decided on this and nothing else: a keep recorded for pixels the layer
        // never wrote is restored over the card for the next eight frames, which is a glass
        // card that keeps its border and its text and loses its frost.
        let landed = ended.as_ref().is_some_and(|ended| ended.landed);
        if landed && !restoring {
            // The frame wrote this region with this frame's paint, and `writes` — the damage, a
            // prediction made before the first op ran — does not say so. A later reader whose
            // capture reaches over this box sampled pixels that are no longer there, so the
            // validity set grows here as the frame paints.
            self.rebuilt.push(*region);
        }
        match ended {
            Some(ended) => {
                state.pass = Some(ended.pass);
                state.closing = Some(encode_census::composite_sink);
                state.ortho_offset = ended.ortho;
            }
            // The layer could not close. Recover the pass the parent was drawing in rather than
            // leaving the frame with none: every later op skips when no pass is open, so one
            // layer that could not composite used to blank everything drawn after it — which is
            // a label that appears only when nothing precedes it in the op stream.
            None => self.reopen_parent(state, enc_ptr),
        }
        // A composite whose region is inside a shift clip is retained for a hit that cannot happen:
        // the clip is in `writes` on every frame it covers, so the next frame's hit test refuses it
        // before it can be shown. Storing it pays the copy now and the bytes until it is evicted,
        // which is what a page of glass does on every scroll frame it is not compensated for.
        let still = keep
            .as_ref()
            .is_none_or(|keep| !self.moved.iter().any(|clip| clip.intersects(&keep.region)));
        if let Some(keep) = keep.filter(|_| landed && still) {
            // The composite is only on the target once its pass closes, so the copy that keeps it
            // happens here, after the pass this method just stored ends.
            state.close();
            state.pass = None;
            state.reset_caches();
            encode_census::copy();
            self.layers.retain_composite(RetainComposite {
                gpu: self.gpu,
                filter_layout: &self.pipes.filter_layout,
                src_origin_buf: &self.buffers.src_origin_buf,
                key: keep,
                // SAFETY: no pass is open here — the composite's was just closed — and the
                // encoder is exclusive to this executor for the frame.
                encoder: unsafe { &mut *enc_ptr },
            });
            // Reopen on the parent so the next op has a pass to draw into. Charged to the
            // composite's sink: it stands in for the draws this frame did not have to make.
            self.reopen_parent(state, enc_ptr);
        }
        state.reset_caches();
    }

    /// Reopens the pass of the target the executor is drawing into, after a copy or a failed
    /// composite closed it.
    ///
    /// The target is the current parent — a layer's content target when one is open, the frame
    /// target otherwise — never the frame target by default. Reopening on the frame target while
    /// a layer was open put every later sibling at surface origin, outside that layer's clip: the
    /// card's own composite then covered them, so what survived depended on paint order, and
    /// "depends on paint order" is what a flicker is.
    fn reopen_parent(&mut self, state: &mut DrawState<'a>, enc_ptr: *mut wgpu::CommandEncoder) {
        state.close();
        let parent = self.current_target();
        let view = self.layers.parent_view(&self.gpu.persistent_view);
        let Ok(ortho) =
            self.buffers
                .alloc_ortho(parent.device_width, parent.device_height, parent.origin)
        else {
            tracing::debug!("riode-wgpu: no ortho slot to reopen the scene pass; ops will skip");
            state.pass = None;
            state.reset_caches();
            return;
        };
        // SAFETY: the caller has closed every pass it opened, and the encoder is exclusive to
        // this executor for the frame.
        let begin = unsafe {
            (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-scene-reopen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: self.gpu.timing.marks(GpuPhase::Scene),
                multiview_mask: None,
            })
        };
        state.pass = Some(erase_pass(begin));
        state.closing = Some(encode_census::composite_sink);
        state.ortho_offset = ortho;
        state.reset_caches();
    }

    /// What the frame's capture plan says about this op, as the begin needs it.
    fn capture_join(&self, index: usize) -> Option<CaptureJoin> {
        let group = self.capture_plan.group(index)?;
        // A group of one has nothing to share: it copies exactly what it samples, which is what
        // it would do anyway.
        (group.members > 1).then_some(CaptureJoin { rect: group.rect })
    }

    /// The `BeginLayer` arm, out of `dispatch_op` so that op stays a dispatch table.
    #[allow(clippy::too_many_arguments)]
    fn begin_layer_op(
        &mut self,
        state: &mut DrawState<'a>,
        op: &Op,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        region_sized: &[bool],
        index: usize,
        skip: &mut usize,
        runner: &MaterialRunner<'_>,
    ) {
        let Op::BeginLayer {
            id,
            region,
            content,
            scissor: _,
            paint,
            mask_cut,
            fresh,
            clear_start,
            clear_count,
            revision,
            ordinal,
            cacheable,
        } = op
        else {
            return;
        };
        let hit = self.begin_layer(
            state,
            LayerBegin {
                enc_ptr,
                root_layer_regions,
                region,
                content,
                paint,
                mask_cut: *mask_cut,
                fresh: *fresh,
                clear_start: *clear_start,
                clear_count: *clear_count,
                region_sized: region_sized[index],
                resolution: Self::layer_resolution(paint, region, region_sized[index]),
                capture: self.capture_join(index),
                // A node that declares its own resolution is not retained: neither cache key
                // carries the ratio, so a cached slot could be restored into a target of the
                // other size (II.7.4).
                cache: (*cacheable && !paint.declares_resolution()).then_some(LayerCache {
                    key: LayerKey {
                        id: *id,
                        ordinal: *ordinal,
                    },
                    revision: *revision,
                }),
            },
            runner,
        );
        if hit {
            *skip = 1;
        }
    }

    fn base_quads(&self, state: &mut DrawState<'a>, start: u32, count: u32) {
        let pipes = self.pipes;
        let buffers = self.buffers;
        let target = self.current_target();
        let Some(p) = state.pass.as_mut() else {
            // No pass is open for this op: there is nothing to draw into, so
            // skip it instead of taking the frame down. Traced, because an op that
            // reaches here was selected, planned and then not drawn: without the line
            // the trace shows the op and the frame disagrees, and the gap is invisible.
            riode_core::runtime::frame_trace::event(
                "raster.skip",
                format_args!("kind=base-quads reason=no-pass"),
            );
            return;
        };
        let full = (0, 0, target.width, target.height);
        if state.scissor != Some(full) {
            p.set_scissor_rect(full.0, full.1, full.2, full.3);
            state.scissor = Some(full);
        }
        apply_pipeline_cached(p, &pipes.rect_replace_pipeline, &mut state.pipeline);
        apply_bind_group_cached(
            p,
            0,
            &buffers.ortho_bg,
            &[state.ortho_offset.offset()],
            &mut state.group0,
        );
        p.set_vertex_buffer(0, buffers.vert_buf.slice(..));
        encode_census::drawn(count, 1);
        p.draw(start..start + count, 0..1);
    }

    fn after_children(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        op: OverlayOp<'_>,
        runner: &MaterialRunner<'_>,
    ) {
        let OverlayOp {
            region,
            content,
            paint,
            scissor,
        } = op;
        self.draw_phase(
            state,
            enc_ptr,
            runner,
            PhaseDraw {
                region,
                content: Some(content),
                paint,
                phase: crate::compose::GroupPhase::Overlay,
                scissor: *scissor,
                stage_geo: None,
                mask_cut: riode_core::scene::command::MaskCut::Surface,
                // A `Chain` op is one overlay stamp: the lane batches surfaces only.
                rest: &[],
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn glyphs(
        &self,
        state: &mut DrawState<'a>,
        range: (u32, u32),
        scissor: &Option<ResolvedRect>,
        linear: bool,
        page: u16,
    ) {
        let (start, count) = range;
        let pipes = self.pipes;
        let buffers = self.buffers;
        let target = self.current_target();
        let previous = &mut state.scissor;
        // The page is resolved before the pass, and the draw binds the page it got: a range naming
        // a page this atlas never created is dropped here rather than drawn against page 0, whose
        // coverage sits at different UVs.
        let Some(atlas_page) = self.atlas.page(page) else {
            tracing::warn!(
                page,
                "riode: glyph range names an atlas page this renderer does not hold"
            );
            return;
        };
        let Some(p) = state.pass.as_mut() else {
            // No pass is open for this op: there is nothing to draw into, so
            // skip it instead of taking the frame down. Traced, because an op that
            // reaches here was selected, planned and then not drawn: without the line
            // the trace shows the op and the frame disagrees, and the gap is invisible.
            riode_core::runtime::frame_trace::event(
                "raster.skip",
                format_args!("kind=glyphs reason=no-pass"),
            );
            return;
        };
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            // The page says which shader: a coverage page is tinted by the run's colour, a colour
            // page is sampled as it is (its pixels are the picture, and `fs_colour` only scales
            // opacity). One branch, at the one place that already had the page in hand.
            let pipeline = match atlas_page.ink() {
                Ink::Mask => &pipes.glyph_pipeline,
                Ink::Colour => &pipes.glyph_colour_pipeline,
            };
            apply_pipeline_cached(p, pipeline, &mut state.pipeline);
            apply_bind_group_cached(
                p,
                0,
                &buffers.ortho_bg,
                &[state.ortho_offset.offset()],
                &mut state.group0,
            );
            apply_bind_group_cached(p, 1, atlas_page.bind_group(linear), &[], &mut state.group1);
            p.set_vertex_buffer(0, buffers.glyph_buf.slice(..));
            encode_census::drawn(count, 1);
            p.draw(start..start + count, 0..1);
        }
    }

    fn paths(&self, state: &mut DrawState<'a>, range: (u32, u32), scissor: &Option<ResolvedRect>) {
        let (start, count) = range;
        let pipes = self.pipes;
        let buffers = self.buffers;
        let target = self.current_target();
        let previous = &mut state.scissor;
        let Some(p) = state.pass.as_mut() else {
            // No pass is open for this op: there is nothing to draw into, so
            // skip it instead of taking the frame down. Traced, because an op that
            // reaches here was selected, planned and then not drawn: without the line
            // the trace shows the op and the frame disagrees, and the gap is invisible.
            riode_core::runtime::frame_trace::event(
                "raster.skip",
                format_args!("kind=paths reason=no-pass"),
            );
            return;
        };
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            apply_pipeline_cached(p, &pipes.path_pipeline, &mut state.pipeline);
            apply_bind_group_cached(
                p,
                0,
                &buffers.ortho_bg,
                &[state.ortho_offset.offset()],
                &mut state.group0,
            );
            p.set_vertex_buffer(0, buffers.path_buf.slice(..));
            encode_census::drawn(count, 1);
            p.draw(start..start + count, 0..1);
        }
    }

    fn images(
        &self,
        state: &mut DrawState<'a>,
        range: (u32, u32),
        scissor: &Option<ResolvedRect>,
        bind: u32,
    ) {
        let (start, count) = range;
        let pipes = self.pipes;
        let buffers = self.buffers;
        let target = self.current_target();
        let previous = &mut state.scissor;
        let Some(p) = state.pass.as_mut() else {
            // No pass is open for this op: there is nothing to draw into, so
            // skip it instead of taking the frame down. Traced, because an op that
            // reaches here was selected, planned and then not drawn: without the line
            // the trace shows the op and the frame disagrees, and the gap is invisible.
            riode_core::runtime::frame_trace::event(
                "raster.skip",
                format_args!("kind=images reason=no-pass"),
            );
            return;
        };
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            if let Some(img) = self.batch.image_binds.get(bind as usize) {
                apply_pipeline_cached(p, &pipes.image_pipeline, &mut state.pipeline);
                apply_bind_group_cached(
                    p,
                    0,
                    &buffers.ortho_bg,
                    &[state.ortho_offset.offset()],
                    &mut state.group0,
                );
                apply_bind_group_cached(p, 1, &img.bind, &[], &mut state.group1);
                p.set_vertex_buffer(0, buffers.image_buf.slice(..));
                encode_census::drawn(count, 1);
                p.draw(start..start + count, 0..1);
            }
        }
    }

    fn surface_direct(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        op: SurfaceOp<'_>,
        runner: &MaterialRunner<'_>,
    ) {
        let SurfaceOp {
            region,
            content,
            paint,
            scissor,
            rest,
        } = op;
        self.draw_bundle(
            state,
            enc_ptr,
            runner,
            BundleDraw {
                region,
                content,
                paint,
                scissor,
                rest,
                // An in-pass node paints only its own surface: that is what its mask cuts.
                mask_cut: riode_core::scene::command::MaskCut::Surface,
            },
        );
    }
}

/// Decide, per `BeginLayer`, whether it can render into a region-sized target.
///
/// Content that reads the parent capture, or lands a non-normal blend, forces a surface-sized
/// target unless the paint declared a resolution of its own: a declaration is a request for a
/// target at that size, and the composed passes are written against device space
/// (`in.device`), so a nested child inside a resolved parent is not placed by the parent's
/// texel grid. Chain and overlay content is allowed either way: their composed WGSL subtracts
/// the target origin.
fn region_sized_layers(ops: &[Op], sw: u32, sh: u32) -> Vec<bool> {
    // A region-sized parent may contain nested layers: their composites are rebased by the
    // parent's ortho origin. Only children that snapshot the parent (backdrop readers) or use a
    // non-normal blend force the parent back to a surface-sized target, unless the parent asked
    // for a size of its own.
    let mut complex = vec![false; ops.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (index, op) in ops.iter().enumerate() {
        match op {
            Op::BeginLayer { paint, .. } => {
                let child_complex = paint.reads_backdrop()
                    || paint
                        .composite
                        .as_ref()
                        .is_some_and(|effect| !effect.landing().is_normal());
                if child_complex {
                    if let Some(&outer) = stack.last() {
                        complex[outer] = true;
                    }
                }
                stack.push(index);
            }
            Op::EndLayer { .. } => {
                stack.pop();
            }
            _ => {}
        }
    }
    let mut out = vec![false; ops.len()];
    for (index, op) in ops.iter().enumerate() {
        let Op::BeginLayer { region, paint, .. } = op else {
            continue;
        };
        let width = texel::offset(region.width, Rounding::Ceil);
        let height = texel::offset(region.height, Rounding::Ceil);
        let smaller = width < sw || height < sh;
        let plain_composite = paint
            .composite
            .as_ref()
            .is_none_or(|effect| effect.landing().is_normal());
        // A paint that declared a resolution asked for a target of its own size, so it keeps one
        // even when it holds a nested backdrop reader: every absolute quantity a composite pass
        // reads is device-space (`in.device`), so a nested child is not placed by the parent's
        // texel grid.
        let declared = paint.declares_resolution();
        out[index] = smaller && (!complex[index] || declared) && plain_composite;
    }
    out
}

pub(crate) struct ScenePassExecutor<'a> {
    pub(super) gpu: &'a WgpuContext,
    pub(super) pipes: &'a Pipelines,
    pub(super) batch: &'a Batch,
    pub(super) buffers: &'a StagingBuffers,
    pub(super) layers: &'a mut LayerPool,
    pub(super) materials: &'a mut MaterialPipelineCache,
    pub(super) atlas: &'a GlyphAtlas,
    pub(super) scale: f32,
    /// The surface's own factor, for a pass payload that states a device unit.
    pub(super) density: f32,
    /// This renderer's reference arm: no layer is cached or retained, and every pass materialises
    /// in a group of its own.
    pub(super) reference: bool,
    pub(super) sw: u32,
    pub(super) sh: u32,
    /// The frame's plan, recorded as it executes.
    pub(super) plan: &'a mut FramePlan,
    /// Whether to record into it. Off unless asked: this is the whole cost of the recorder.
    pub(super) record: bool,
    /// What the root capture already holds this frame, shared between the cards that sample it.
    pub(super) capture: &'a mut CaptureShare,
    /// Which ops the frame's ops say may share one capture. Computed when execution starts.
    pub(super) capture_plan: CapturePlan,
    /// The regions this frame **writes**, in device px: what it erases and paints, plus the clips
    /// a scroll shift moved. Device, because that is the space of the ops it is compared against.
    ///
    /// Not the incoming damage. The erase is a superset — it also carries last frame's stale
    /// root-layer regions and the boxes `expand_unclipped_rebuilds` widens — and the two caches that
    /// read this value are the two that must never be told "nothing touched your region" about
    /// pixels the frame wiped: a retained composite (which would be restored over freshly painted
    /// content) and the capture ledger (which would join a snapshot taken before the wipe).
    pub(super) writes: &'a [ResolvedRect],
    /// The regions this frame **erased**, in device px: `writes` plus the widenings the base fill
    /// covers, or the whole target on a clear frame.
    ///
    /// Only the capture ledger reads this. A capture is a copy of the frame target taken at some
    /// point in the frame, and the base fill wipes its whole set in the base colour before any
    /// chunk paints — so a snapshot taken before that holds the erase, not the scene, wherever a
    /// chunk does not paint over it.
    pub(super) erased: &'a [ResolvedRect],
    /// The regions this frame has already **rebuilt** a layer into, in device px, appended as it
    /// paints.
    ///
    /// `writes` is the damage, and the damage is a prediction made before the first op ran, so it
    /// cannot contain what the frame itself re-composited. A card rebuilt because something changed
    /// inside its capture writes its own box — and a later reader whose capture reaches over that
    /// box sampled pixels that are no longer there, while the damage still says nothing touched it.
    /// The set grows here for that reader, and only for a *rebuild*: a restored composite puts back
    /// the pixels the frame would have shown anyway, so nothing under it became stale.
    pub(super) rebuilt: Vec<ResolvedRect>,
    /// The clips a scroll shift moved this frame, in device px — the set admission reads.
    ///
    /// Separate from `writes`, which merges these with the damage: a damage rect invalidates a
    /// composite for one frame, while a shift clip keeps invalidating it for as long as the shift
    /// lasts.
    pub(super) moved: &'a [ResolvedRect],
    /// Layers skipped whole this frame, each still awaiting the matching `EndLayer` to consume.
    ///
    /// A culled layer is never opened, so its end must not composite, pop the stack or retire a
    /// slot: the counter is how the end knows. Nested pairs inside a skipped region never reach
    /// this, because `run_ops` consumes them with its own depth count.
    pub(super) culled_layers: usize,
}

impl<'a> ScenePassExecutor<'a> {
    fn reset_layer_stack(&mut self) {
        if self.layers.stack.is_empty() {
            return;
        }
        tracing::warn!(
            open = self.layers.stack.len(),
            "riode-wgpu: unclosed layer(s) at frame start; resetting executor stack"
        );
        self.layers.stack.clear();
    }

    #[instrument(skip_all, fields(ops = %self.batch.ops.len(), sw = %self.sw, sh = %self.sh))]
    pub(crate) fn execute(
        mut self,
        enc: &mut wgpu::CommandEncoder,
        scene_load: wgpu::LoadOp<wgpu::Color>,
    ) {
        // Emission clears its own stack each frame; the executor's must not
        // outlive a frame. An unbalanced op stream (a scene bug or an early
        // return mid-frame) would otherwise route this frame's draws into a
        // stale layer, and a later stray EndLayer would leave `pass` as
        // `None` for the next op's unwrap.
        self.reset_layer_stack();
        let mut root_layer_regions: Vec<ResolvedRect> = Vec::new();
        let runner = MaterialRunner {
            gpu: self.gpu,
            buffers: self.buffers,
            effect_sampler: &self.pipes.effect_sampler,
            scale: self.scale,
            density: self.density,
            sw: self.sw,
            sh: self.sh,
            fusion: Fusion::of(self.reference),
            origin: Point::new(0.0, 0.0),
        };
        let enc_ptr: *mut wgpu::CommandEncoder = enc;
        // The damage covers the *fill*, which is what the frame is told to repaint. It cannot
        // stand for the draws: an op's scissor is its clip, not the damage, so a replayed chunk
        // paints its whole op. Each op outside a layer notes itself, in `note_draw_write`.
        let erased: Vec<ResolvedRect> = self.erased.to_vec();
        for rect in erased {
            self.capture.note_write(rect);
        }
        let region_sized = region_sized_layers(&self.batch.ops, self.sw, self.sh);
        self.capture_plan =
            capture_plan::capture_plan(&self.batch.ops, self.scale, self.sw, self.sh);
        let mut state: DrawState<'a> = begin_scene_pass(
            enc_ptr,
            &self.gpu.persistent_view,
            scene_load,
            UniformSlot::surface(),
            self.gpu.timing.marks(GpuPhase::Scene),
        );
        self.run_ops(
            &mut state,
            enc_ptr,
            &mut root_layer_regions,
            &region_sized,
            &runner,
        );
        self.layers.stale_root_layers = root_layer_regions;
    }

    #[allow(clippy::too_many_arguments)]
    fn run_ops(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        region_sized: &[bool],
        runner: &MaterialRunner<'_>,
    ) {
        let mut skip = 0usize;
        for (index, op) in self.batch.ops.iter().enumerate() {
            self.trace(state, index, op);
            if skip > 0 {
                riode_core::runtime::frame_trace::event(
                    "raster.skip",
                    format_args!("index={index} reason=inside-a-skipped-layer"),
                );
                match op {
                    Op::BeginLayer { .. } => skip += 1,
                    Op::EndLayer {
                        start,
                        count,
                        scissor,
                        region,
                        content,
                        paint,
                        ..
                    } => {
                        skip -= 1;
                        if skip == 0 && self.culled_layers > 0 {
                            // The layer this end closes was never opened: nothing to composite,
                            // and the stack it would pop was never pushed.
                            self.culled_layers -= 1;
                        } else if skip == 0 {
                            self.end_layer(
                                state, enc_ptr, scissor, region, content, paint, *start, *count,
                                runner,
                            );
                        }
                    }
                    _ => {}
                }
                continue;
            }
            self.dispatch_op(
                state,
                index,
                op,
                enc_ptr,
                root_layer_regions,
                region_sized,
                &mut skip,
                runner,
            );
        }
    }
    /// Notes what an op paints on the frame target, which is what a shared capture has to outlive.
    ///
    /// Only ops outside a layer: inside one, the draw lands on the layer's own target and the
    /// *composite* is the write the surface sees. `BaseQuads` is the damage fill and is noted once
    /// before the first op; `Glyphs` and `Images` carry no rect of their own, so they are taken as
    /// the whole surface, as `CapturePlan` takes them.
    fn note_draw_write(&mut self, op: &Op) {
        if !self.layers.stack.is_empty() {
            return;
        }
        match op {
            Op::SurfaceDirect {
                region, instances, ..
            } => {
                // Every box the stamp draws writes, not just the op's own: a capture has to
                // outlive what reads it, and a batch is several writes in one op.
                self.capture.note_write(*region);
                for placement in instances.iter().flat_map(|list| list.iter()) {
                    self.capture.note_write(placement.region);
                }
            }
            Op::Chain { region, .. } => {
                let rect = *region;
                self.capture.note_write(rect);
            }
            Op::Glyphs { scissor, .. } | Op::Images { scissor, .. } | Op::Path { scissor, .. } => {
                let rect = match scissor {
                    Some(rect) => *rect,
                    None => ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(self.sw as f32)
                        .height(self.sh as f32)
                        .build(),
                };
                self.capture.note_write(rect);
            }
            _ => {}
        }
    }

    /// Whether a layer's paint box misses the clip it was emitted under, on one pixel of slack.
    ///
    /// The slack is the same one `Batch::op_bounds` pads with: rounding a clip and a box outward
    /// can put a fraction of a texel between them, and a sample is only written when the two
    /// genuinely overlap.
    fn outside_clip(region: &ResolvedRect, scissor: Option<&ResolvedRect>) -> bool {
        let Some(clip) = scissor else {
            return false;
        };
        !region.intersects(&clip.outset(Outsets::all(1.0)))
    }

    /// Whether this op's own clip excludes all of its geometry, so the draw is a no-op.
    ///
    /// The clip is `chunk ∩ damage` on a repaint, which narrows the *pixels*; it did not narrow
    /// the work, so a repainted chunk reissued every op it held and let the rasterizer reject the
    /// ones that fell outside. A draw whose padded bounds (`Batch::op_bounds`, one device pixel
    /// of slack over the scissor's outward rounding) miss its scissor writes no sample, so not
    /// issuing it cannot change the frame.
    ///
    /// Only leaf draws qualify. An op with no clip paints the whole surface; `BaseQuads` scissors
    /// to the full target by design; a layer pair carries a target clear, a snapshot and the
    /// stack accounting, so it is never skipped. A paint that reads the backdrop can also write a
    /// capture another card samples later in the frame, which is state, not just pixels.
    fn culled(&self, index: usize, op: &Op) -> bool {
        let scissor = match op {
            Op::Glyphs { scissor, .. } | Op::Images { scissor, .. } | Op::Path { scissor, .. } => {
                scissor
            }
            Op::SurfaceDirect { paint, scissor, .. } | Op::Chain { paint, scissor, .. }
                if !paint.reads_backdrop() =>
            {
                scissor
            }
            _ => return false,
        };
        let Some(clip) = scissor else {
            return false;
        };
        self.batch
            .op_bounds
            .get(index)
            .is_some_and(|bounds| !bounds.intersects(clip))
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_op(
        &mut self,
        state: &mut DrawState<'a>,
        index: usize,
        op: &Op,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        region_sized: &[bool],
        skip: &mut usize,
        runner: &MaterialRunner<'_>,
    ) {
        if self.culled(index, op) {
            encode_census::culled();
            // The op was planned and selected, and its own bounds say it lands outside the clip it
            // would draw under. Traced because the census counts it and the trace did not.
            riode_core::runtime::frame_trace::event(
                "raster.skip",
                format_args!("index={index} reason=cull"),
            );
            return;
        }
        if let Op::BeginLayer {
            region, scissor, ..
        } = op
        {
            if Self::outside_clip(region, scissor.as_ref()) {
                // The repaint unit is the layer, not the chunk: a layer whose box and clip do not
                // meet cannot land a sample inside the clip, so its clear, its capture, its level
                // chain and its composite are all work the frame cannot see. Nothing else samples
                // it — a layer's content and capture are read by its own children and its own
                // composite, both of which are inside the pair being skipped.
                *skip = 1;
                self.culled_layers += 1;
                encode_census::culled_layer();
                return;
            }
        }
        self.note_draw_write(op);
        match op {
            Op::BeginLayer { .. } => self.begin_layer_op(
                state,
                op,
                enc_ptr,
                root_layer_regions,
                region_sized,
                index,
                skip,
                runner,
            ),
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                content,
                paint,
            } => self.end_layer(
                state, enc_ptr, scissor, region, content, paint, *start, *count, runner,
            ),
            Op::BaseQuads { start, count } => self.base_quads(state, *start, *count),
            Op::Chain {
                region,
                content,
                paint,
                scissor,
            } => self.after_children(
                state,
                enc_ptr,
                OverlayOp {
                    region,
                    content,
                    paint,
                    scissor,
                },
                runner,
            ),
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
                page,
            } => self.glyphs(state, (*start, *count), scissor, *linear, *page),
            Op::Images {
                start,
                count,
                scissor,
                bind,
            } => self.images(state, (*start, *count), scissor, *bind),
            Op::Path {
                start,
                count,
                scissor,
            } => self.paths(state, (*start, *count), scissor),
            Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
                instances,
            } => self.surface_direct(
                state,
                enc_ptr,
                SurfaceOp {
                    region,
                    content,
                    paint,
                    scissor: *scissor,
                    rest: instances.as_deref().unwrap_or_default(),
                },
                runner,
            ),
        }
    }
}
