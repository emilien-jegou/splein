// Responsibility: Executes ordered scene operations through WGPU render passes.

mod imports {
    pub(super) use crate::command::{Batch, Op};
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::material_pipeline::MaterialPipelineCache;
    pub(super) use crate::pipeline::{GlyphVertex, Pipelines, RectVertex};
    pub(super) use crate::renderer::buffers::StagingBuffers;
    pub(super) use crate::renderer::layers::{FilterSlotSpec, LayerPool, OpenLayer};
    pub(super) use crate::renderer::material_runner::{MaterialRunner, UnderlayDraw};
    pub(super) use riode::foundation::{LayerPaint, ResolvedRect};
}

use self::imports::*;
use tracing::instrument;
mod layer_ops;
mod layer_trace;
mod pass_state;
mod trace;
use layer_ops::LayerRegions;
use pass_state::{
    apply_bind_group_cached, apply_pipeline_cached, apply_scissor_cached, erase_pass, ScissorState,
};
use trace::trace_op;

fn begin_scene_pass<'a>(
    enc_ptr: *mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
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
    }
}

struct LayerBegin<'a> {
    enc_ptr: *mut wgpu::CommandEncoder,
    root_layer_regions: &'a mut Vec<ResolvedRect>,
    region: &'a ResolvedRect,
    surface_region: &'a ResolvedRect,
    paint: &'a LayerPaint,
    fresh: bool,
    clear_start: u32,
    clear_count: u32,
}

struct OverlayOp<'a> {
    region: &'a ResolvedRect,
    paint: &'a LayerPaint,
    scissor: &'a Option<ResolvedRect>,
}

struct SurfaceOp<'a> {
    region: &'a ResolvedRect,
    underlay: &'a ResolvedRect,
    paint: &'a LayerPaint,
}

struct DrawState<'a> {
    pass: Option<wgpu::RenderPass<'a>>,
    scissor: Option<(u32, u32, u32, u32)>,
    pipeline: Option<*const wgpu::RenderPipeline>,
    group0: Option<*const wgpu::BindGroup>,
    group1: Option<*const wgpu::BindGroup>,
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
    ) {
        let LayerBegin {
            enc_ptr,
            root_layer_regions,
            region,
            surface_region,
            paint,
            fresh,
            clear_start,
            clear_count,
        } = begin;
        drop(state.pass.take());
        state.reset_caches();
        let needs_backdrop = self.execute_begin_layer(
            enc_ptr,
            root_layer_regions,
            LayerRegions {
                region,
                surface_region,
                fresh,
            },
            paint,
        );
        let slot = self.layers.stack.last().unwrap().slot;
        let layer_view = &self.layers.pool[slot].view;
        let previous = &mut state.scissor;
        let (sw, sh) = (self.sw, self.sh);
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
        if clear_count > 0 && !needs_backdrop {
            let (x0, y0) = (region.x.max(0.0), region.y.max(0.0));
            let (x1, y1) = (
                (region.x + region.width).max(0.0),
                (region.y + region.height).max(0.0),
            );
            let x0 = x0.min(self.sw as f32) as u32;
            let y0 = y0.min(self.sh as f32) as u32;
            let x1 = x1.min(self.sw as f32) as u32;
            let y1 = y1.min(self.sh as f32) as u32;
            if x1 > x0 && y1 > y0 {
                p.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                p.set_pipeline(&self.pipes.rect_replace_pipeline);
                p.set_bind_group(0, &self.buffers.ortho_bg, &[]);
                p.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
                p.draw(clear_start..clear_start + clear_count, 0..1);
            }
        }
        if (paint.shape.is_some() || paint.surface.is_some() || paint.underlay.is_some())
            && apply_scissor_cached(
                &mut p,
                &Some(*region),
                Some(slot),
                ScissorState { sw, sh, previous },
            )
        {
            runner.draw_underlay(
                self.materials,
                &mut p,
                UnderlayDraw {
                    draw: region,
                    content: surface_region,
                    paint,
                },
            );
            runner.draw_surface(self.materials, &mut p, surface_region, paint);
        }
        // SAFETY: the pass is finished before the encoder is reused.
        state.pass = Some(unsafe { erase_pass(p) });
        state.reset_caches();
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
        surface_region: &ResolvedRect,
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
            let previous = &mut state.scissor;
            let (sw, sh) = (self.sw, self.sh);
            let p = state.pass.as_mut().unwrap();
            if apply_scissor_cached(
                p,
                &Some(*surface_region),
                self.layers.stack.last().map(|layer| layer.slot),
                ScissorState { sw, sh, previous },
            ) {
                runner.draw_after_children(self.materials, p, surface_region, paint);
            }
        }
        drop(state.pass.take());
        state.pass = self.execute_end_layer(
            enc_ptr,
            runner,
            kept,
            scissor,
            surface_region,
            paint,
            start,
            count,
        );
        state.reset_caches();
    }

    fn base_quads(&self, state: &mut DrawState<'a>, start: u32, count: u32) {
        let pipes = self.pipes;
        let buffers = self.buffers;
        let p = state.pass.as_mut().unwrap();
        if state.scissor != Some((0, 0, self.sw, self.sh)) {
            p.set_scissor_rect(0, 0, self.sw, self.sh);
            state.scissor = Some((0, 0, self.sw, self.sh));
        }
        apply_pipeline_cached(p, &pipes.rect_replace_pipeline, &mut state.pipeline);
        apply_bind_group_cached(p, 0, &buffers.ortho_bg, &mut state.group0);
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
        let previous = &mut state.scissor;
        let (sw, sh) = (self.sw, self.sh);
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            ScissorState { sw, sh, previous },
        ) {
            runner.draw_after_children(self.materials, p, region, paint);
            state.pipeline = None;
            state.group0 = None;
            state.group1 = None;
        }
    }

    fn glyphs(
        &self,
        state: &mut DrawState<'a>,
        range: (u32, u32),
        scissor: &Option<ResolvedRect>,
        linear: bool,
    ) {
        let (start, count) = range;
        let pipes = self.pipes;
        let buffers = self.buffers;
        let previous = &mut state.scissor;
        let (sw, sh) = (self.sw, self.sh);
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            ScissorState { sw, sh, previous },
        ) {
            apply_pipeline_cached(p, &pipes.glyph_pipeline, &mut state.pipeline);
            apply_bind_group_cached(p, 0, &buffers.ortho_bg, &mut state.group0);
            apply_bind_group_cached(
                p,
                1,
                if linear {
                    self.glyph_bg_linear
                } else {
                    self.glyph_bg_nearest
                },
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
        let previous = &mut state.scissor;
        let (sw, sh) = (self.sw, self.sh);
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            ScissorState { sw, sh, previous },
        ) {
            if let Some(img) = self.batch.image_binds.get(bind as usize) {
                apply_pipeline_cached(p, &pipes.image_pipeline, &mut state.pipeline);
                apply_bind_group_cached(p, 0, &buffers.ortho_bg, &mut state.group0);
                apply_bind_group_cached(p, 1, &img.bind, &mut state.group1);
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
            underlay: underlay_region,
            paint,
        } = op;
        let previous = &mut state.scissor;
        let (sw, sh) = (self.sw, self.sh);
        let p = state.pass.as_mut().unwrap();
        if apply_scissor_cached(
            p,
            scissor,
            self.layers.stack.last().map(|layer| layer.slot),
            ScissorState { sw, sh, previous },
        ) {
            runner.draw_underlay(
                self.materials,
                p,
                UnderlayDraw {
                    draw: underlay_region,
                    content: region,
                    paint,
                },
            );
            runner.draw_surface(self.materials, p, region, paint);
            state.pipeline = None;
            state.group0 = None;
            state.group1 = None;
        }
    }
}

pub(crate) struct ScenePassExecutor<'a> {
    pub(super) gpu: &'a WgpuContext,
    pub(super) pipes: &'a Pipelines,
    pub(super) batch: &'a Batch,
    pub(super) buffers: &'a StagingBuffers,
    pub(super) layers: &'a mut LayerPool,
    pub(super) materials: &'a mut MaterialPipelineCache,
    pub(super) glyph_bg_linear: &'a wgpu::BindGroup,
    pub(super) glyph_bg_nearest: &'a wgpu::BindGroup,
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
        };
        let enc_ptr: *mut wgpu::CommandEncoder = enc;
        let mut state: DrawState<'a> =
            begin_scene_pass(enc_ptr, &self.gpu.persistent_view, scene_load);
        for (index, op) in self.batch.ops.iter().enumerate() {
            self.trace(&state, index, op);
            match op {
                Op::BeginLayer {
                    region,
                    surface_region,
                    paint,
                    fresh,
                    clear_start,
                    clear_count,
                } => self.begin_layer(
                    &mut state,
                    LayerBegin {
                        enc_ptr,
                        root_layer_regions: &mut root_layer_regions,
                        region,
                        surface_region,
                        paint,
                        fresh: *fresh,
                        clear_start: *clear_start,
                        clear_count: *clear_count,
                    },
                    &runner,
                ),
                Op::EndLayer {
                    start,
                    count,
                    scissor,
                    region: _,
                    surface_region,
                    paint,
                } => self.end_layer(
                    &mut state,
                    enc_ptr,
                    &mut kept,
                    scissor,
                    surface_region,
                    paint,
                    *start,
                    *count,
                    &runner,
                ),
                Op::BaseQuads { start, count } => self.base_quads(&mut state, *start, *count),
                Op::AfterChildren {
                    region,
                    paint,
                    scissor,
                } => self.after_children(
                    &mut state,
                    OverlayOp {
                        region,
                        paint,
                        scissor,
                    },
                    &runner,
                ),
                Op::Glyphs {
                    start,
                    count,
                    scissor,
                    linear,
                } => self.glyphs(&mut state, (*start, *count), scissor, *linear),
                Op::Images {
                    start,
                    count,
                    scissor,
                    bind,
                } => self.images(&mut state, (*start, *count), scissor, *bind),
                Op::SurfaceDirect {
                    region,
                    underlay_region,
                    paint,
                    scissor,
                } => self.surface_direct(
                    &mut state,
                    SurfaceOp {
                        region,
                        underlay: underlay_region,
                        paint,
                    },
                    scissor,
                    &runner,
                ),
            }
        }
        self.layers.stale_root_layers = root_layer_regions;
    }
}
