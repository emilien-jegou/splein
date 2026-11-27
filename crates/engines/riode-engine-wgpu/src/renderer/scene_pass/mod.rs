// Responsibility: Executes ordered scene operations through WGPU render passes.

mod imports {
    pub(super) use crate::command::{Batch, Op};
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::glyph::atlas::GlyphAtlas;
    pub(super) use crate::material_pipeline::MaterialPipelineCache;
    pub(super) use crate::pipeline::{GlyphVertex, Pipelines, RectVertex};
    pub(super) use crate::renderer::buffers::StagingBuffers;
    pub(super) use crate::renderer::layers::{
        FilterSlotSpec, LayerPool, LayerTarget, MipBindings, OpenLayer,
    };
    pub(super) use crate::renderer::material_runner::{Capture, MaterialRunner, PaintDraw, SurfaceDraw};
    pub(super) use riode::foundation::{LayerPaint, Outsets, Point, ResolvedRect};
}

use self::imports::*;
use tracing::instrument;
mod layer_ops;
mod layer_trace;
mod pass_state;
mod trace;
use layer_ops::{LayerCache, LayerRegions};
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
        origin: backdrop.origin,
        extent: (backdrop.width, backdrop.height),
    })
}

fn begin_scene_pass<'a>(
    enc_ptr: *mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    ortho_offset: u32,
) -> DrawState<'a> {
    // SAFETY: `enc_ptr` is exclusively borrowed; the pass ends before the
    // encoder is touched again.
    let init_pass = unsafe {
        (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("riode-wgpu-scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        })
    };
    // SAFETY: lifetimes are erased by design; the pass is dropped before the
    // encoder is submitted.
    let pass = unsafe { erase_pass(init_pass) };
    DrawState {
        pass: Some(pass),
        scissor: None,
        pipeline: None,
        group0: None,
        group1: None,
        ortho_offset,
    }
}

struct LayerBegin<'a> {
    enc_ptr: *mut wgpu::CommandEncoder,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    paint: &'a LayerPaint,
    fresh: bool,
    clear_start: u32,
    clear_count: u32,
    /// Allocate a `region`-sized target instead of a surface-sized one.
    region_sized: bool,
    /// Retained-cache identity when the layer may be reused.
    cache: Option<LayerCache>,
}

/// Inputs for a possible retained-layer hit at begin.
struct LayerCacheHit<'a> {
    cache: Option<LayerCache>,
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    fresh: bool,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
    region_sized: bool,
}

struct OverlayOp<'a> {
    region: &'a ResolvedRect,
    paint: &'a LayerPaint,
    scissor: &'a Option<ResolvedRect>,
}

/// A direct surface stamp: `region` is the coverage quad, `content` the box
/// the shape geometry resolves against (they differ by the paint outsets).
struct SurfaceOp<'a> {
    region: &'a ResolvedRect,
    content: &'a ResolvedRect,
    paint: &'a LayerPaint,
}

struct DrawState<'a> {
    pass: Option<wgpu::RenderPass<'a>>,
    scissor: Option<(u32, u32, u32, u32)>,
    pipeline: Option<*const wgpu::RenderPipeline>,
    group0: Option<*const wgpu::BindGroup>,
    group1: Option<*const wgpu::BindGroup>,
    /// Dynamic-offset slot of the current target's ortho uniform.
    ortho_offset: u32,
}

impl<'a> DrawState<'a> {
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
            fresh,
            clear_start,
            clear_count,
            region_sized,
            cache,
        } = begin;
        if self.begin_cached_layer(LayerCacheHit {
            cache,
            region,
            content,
            fresh,
            root_layer_regions,
            region_sized,
        }) {
            return true;
        }
        drop(state.pass.take());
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
            region_sized,
        );
        if hit {
            // Content is retained; leave the parent pass open and let the
            // op loop skip the layer body until its EndLayer composites the
            // cached texture.
            return true;
        }
        let slot = self.layers.stack.last().unwrap().slot;
        let layer_view = self
            .layers
            .layer_view(self.layers.stack.last().unwrap())
            .expect("layer content target");
        let ortho = self
            .buffers
            .alloc_ortho(target.width, target.height, target.origin)
            .unwrap_or(0);
        state.ortho_offset = ortho;
        // SAFETY: exclusive access to `enc_ptr` for this pass.
        let mut p = unsafe {
            (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-layer"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: layer_view,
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
        // Every layer target is cleared, backdrop readers included: the
        // snapshot the composite samples lives in its own texture, so a
        // backdrop layer's content starts empty like any other. Skipping the
        // clear here left last frame's content under this frame's, and the
        // composite accumulated it (text darkening, glass turning opaque).
        if clear_count > 0 {
            p.set_scissor_rect(0, 0, target.width, target.height);
            p.set_pipeline(&self.pipes.rect_replace_pipeline);
            p.set_bind_group(0, &self.buffers.ortho_bg, &[ortho]);
            p.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
            p.draw(clear_start..clear_start + clear_count, 0..1);
        }
        if (paint.shape.is_some() || paint.surface.is_some() || paint.underlay.is_some())
            && apply_scissor_cached(
                &mut p,
                &Some(*region),
                ScissorState {
                    target,
                    slot: Some(slot),
                    previous: &mut state.scissor,
                },
            )
        {
            runner.for_target(target).draw_bundle(
                self.materials,
                &mut p,
                PaintDraw {
                    region,
                    content,
                    paint,
                    capture: capture_of(self.layers),
                },
            );
        }
        // SAFETY: the pass is finished before the encoder is reused.
        state.pass = Some(unsafe { erase_pass(p) });
        state.reset_caches();
        false
    }

    fn begin_cached_layer(&mut self, hit: LayerCacheHit<'_>) -> bool {
        let LayerCacheHit {
            cache,
            region,
            content,
            fresh,
            root_layer_regions,
            region_sized,
        } = hit;
        let Some(cache) = cache else {
            return false;
        };
        let target = Self::layer_target(region, region_sized, self.sw, self.sh);
        let scale_q16 = (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
        if !self.layers.cached_hit(
            cache.id,
            cache.revision,
            scale_q16,
            target.width,
            target.height,
        ) {
            return false;
        }
        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        let slot = self.layers.stack.len();
        self.trace_begin_layer(slot, false, region, content);
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop: None,
            target,
            cached: Some(cache.id),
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
        if !riode::runtime::frame_trace::enabled() {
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
        kept: &mut Vec<wgpu::BindGroup>,
        scissor: &Option<ResolvedRect>,
        content: &ResolvedRect,
        paint: &LayerPaint,
        start: u32,
        count: u32,
        runner: &MaterialRunner<'_>,
    ) {
        if paint
            .after_children
            .as_ref()
            .is_some_and(|phase| !phase.is_empty())
        {
            let target = self.current_target();
            let previous = &mut state.scissor;
            let p = state.pass.as_mut().unwrap();
            if apply_scissor_cached(
                p,
                &Some(*content),
                ScissorState {
                    target,
                    slot: self.layers.stack.last().map(|layer| layer.slot),
                    previous,
                },
            ) {
                let capture = capture_of(self.layers);
                runner.for_target(target).draw_surface(
                    self.materials,
                    p,
                    SurfaceDraw {
                        region: content,
                        paint,
                        stage_geo: None,
                        content_region: None,
                        capture,
                        phase: riode_primitives::GroupPhase::Overlay,
                    },
                );
            }
        }
        drop(state.pass.take());
        if let Some((pass, parent_ortho)) = self.execute_end_layer(
            enc_ptr,
            runner,
            kept,
            scissor,
            content,
            paint,
            start,
            count,
        ) {
            state.pass = Some(pass);
            state.ortho_offset = parent_ortho;
        }
        state.reset_caches();
    }

    fn base_quads(&self, state: &mut DrawState<'a>, start: u32, count: u32) {
        let pipes = self.pipes;
        let buffers = self.buffers;
        let target = self.current_target();
        let p = state.pass.as_mut().unwrap();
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
            &[state.ortho_offset],
            &mut state.group0,
        );
        p.set_vertex_buffer(0, buffers.vert_buf.slice(..));
        p.draw(start..start + count, 0..1);
    }

    fn after_children(
        &mut self,
        state: &mut DrawState<'a>,
        op: OverlayOp<'_>,
        runner: &MaterialRunner<'_>,
    ) {
        let OverlayOp {
            region,
            paint,
            scissor,
        } = op;
        let target = self.current_target();
        let previous = &mut state.scissor;
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            let capture = capture_of(self.layers);
            runner.for_target(target).draw_surface(
                self.materials,
                p,
                SurfaceDraw {
                    region,
                    paint,
                    stage_geo: None,
                    content_region: None,
                    capture,
                    phase: riode_primitives::GroupPhase::Overlay,
                },
            );
            state.pipeline = None;
            state.group0 = None;
            state.group1 = None;
        }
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
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            apply_pipeline_cached(p, &pipes.glyph_pipeline, &mut state.pipeline);
            apply_bind_group_cached(
                p,
                0,
                &buffers.ortho_bg,
                &[state.ortho_offset],
                &mut state.group0,
            );
            apply_bind_group_cached(
                p,
                1,
                self.atlas.bind_group(page, linear),
                &[],
                &mut state.group1,
            );
            p.set_vertex_buffer(0, buffers.glyph_buf.slice(..));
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
        let p = state.pass.as_mut().unwrap();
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
                    &[state.ortho_offset],
                    &mut state.group0,
                );
                apply_bind_group_cached(p, 1, &img.bind, &[], &mut state.group1);
                p.set_vertex_buffer(0, buffers.image_buf.slice(..));
                p.draw(start..start + count, 0..1);
            }
        }
    }

    fn surface_direct(
        &mut self,
        state: &mut DrawState<'a>,
        op: SurfaceOp<'_>,
        scissor: &Option<ResolvedRect>,
        runner: &MaterialRunner<'_>,
    ) {
        let SurfaceOp {
            region,
            content,
            paint,
        } = op;
        let target = self.current_target();
        let previous = &mut state.scissor;
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous,
            },
        ) {
            runner.for_target(target).draw_bundle(
                self.materials,
                p,
                PaintDraw {
                    region,
                    content,
                    paint,
                    capture: capture_of(self.layers),
                },
            );
            state.pipeline = None;
            state.group0 = None;
            state.group1 = None;
        }
    }
}

/// Decide, per `BeginLayer`, whether it can render into a region-sized target.
///
/// Nested layers are excluded because their composite pass assumes a
/// surface-sized parent, and backdrop readers keep surface coordinates for
/// their snapshot copies. Chain and overlay content is allowed: their
/// composed WGSL subtracts the target origin.
fn region_sized_layers(ops: &[Op], sw: u32, sh: u32) -> Vec<bool> {
    // A region-sized parent may contain nested layers: their composites are
    // rebased by the parent's ortho origin. Only children that snapshot the
    // parent (backdrop readers) or use a non-normal blend force the parent
    // back to a surface-sized target.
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
        let width = region.width.ceil().max(0.0) as u32;
        let height = region.height.ceil().max(0.0) as u32;
        let smaller = width < sw || height < sh;
        let plain_composite = paint
            .composite
            .as_ref()
            .is_none_or(|effect| effect.landing().is_normal());
        out[index] = smaller && !complex[index] && plain_composite;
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
    pub(super) sw: u32,
    pub(super) sh: u32,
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
        let mut kept: Vec<wgpu::BindGroup> = Vec::new();
        let runner = MaterialRunner {
            gpu: self.gpu,
            buffers: self.buffers,
            effect_sampler: &self.pipes.effect_sampler,
            scale: self.scale,
            sw: self.sw,
            sh: self.sh,
            origin: Point::new(0.0, 0.0),
        };
        let enc_ptr: *mut wgpu::CommandEncoder = enc;
        let region_sized = region_sized_layers(&self.batch.ops, self.sw, self.sh);
        let mut state: DrawState<'a> =
            begin_scene_pass(enc_ptr, &self.gpu.persistent_view, scene_load, 0);
        self.run_ops(
            &mut state,
            enc_ptr,
            &mut root_layer_regions,
            &mut kept,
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
        kept: &mut Vec<wgpu::BindGroup>,
        region_sized: &[bool],
        runner: &MaterialRunner<'_>,
    ) {
        let mut skip = 0usize;
        for (index, op) in self.batch.ops.iter().enumerate() {
            self.trace(state, index, op);
            if skip > 0 {
                match op {
                    Op::BeginLayer { .. } => skip += 1,
                    Op::EndLayer {
                        start,
                        count,
                        scissor,
                        content,
                        paint,
                        ..
                    } => {
                        skip -= 1;
                        if skip == 0 {
                            self.end_layer(
                                state,
                                enc_ptr,
                                kept,
                                scissor,
                                content,
                                paint,
                                *start,
                                *count,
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
                kept,
                region_sized,
                &mut skip,
                runner,
            );
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn dispatch_op(
        &mut self,
        state: &mut DrawState<'a>,
        index: usize,
        op: &Op,
        enc_ptr: *mut wgpu::CommandEncoder,
        root_layer_regions: &mut Vec<ResolvedRect>,
        kept: &mut Vec<wgpu::BindGroup>,
        region_sized: &[bool],
        skip: &mut usize,
        runner: &MaterialRunner<'_>,
    ) {
        match op {
            Op::BeginLayer {
                id,
                region,
                content,
                paint,
                fresh,
                clear_start,
                clear_count,
                revision,
                cacheable,
            } => {
                let hit = self.begin_layer(
                    state,
                    LayerBegin {
                        enc_ptr,
                        root_layer_regions,
                        region,
                        content,
                        paint,
                        fresh: *fresh,
                        clear_start: *clear_start,
                        clear_count: *clear_count,
                        region_sized: region_sized[index],
                        cache: cacheable.then_some(LayerCache {
                            id: *id,
                            revision: *revision,
                        }),
                    },
                    runner,
                );
                if hit {
                    *skip = 1;
                }
            }
            Op::EndLayer {
                start,
                count,
                scissor,
                region: _,
                content,
                paint,
            } => self.end_layer(
                state,
                enc_ptr,
                kept,
                scissor,
                content,
                paint,
                *start,
                *count,
                runner,
            ),
            Op::BaseQuads { start, count } => self.base_quads(state, *start, *count),
            Op::Chain {
                region,
                paint,
                scissor,
            } => self.after_children(
                state,
                OverlayOp {
                    region,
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
            Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
            } => self.surface_direct(
                state,
                SurfaceOp {
                    region,
                    content,
                    paint,
                },
                scissor,
                runner,
            ),
        }
    }
}
