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
        if !self.layers.stack.is_empty() {
            tracing::warn!(
                open = self.layers.stack.len(),
                "riode-wgpu: unclosed layer(s) at frame start; resetting executor stack"
            );
            self.layers.stack.clear();
        }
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
        // SAFETY: `enc_ptr` is exclusively borrowed; the pass ends before the
        // encoder is touched again.
        let init_pass = unsafe {
            (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("riode-wgpu-scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.gpu.persistent_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: scene_load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            })
        };

        // SAFETY: lifetimes are erased by design; the pass is dropped before
        // the encoder is submitted.
        let mut pass = Some(unsafe { erase_pass(init_pass) });
        let mut last_scissor = None;
        let mut last_pipeline = None;
        let mut last_group0 = None;
        let mut last_group1 = None;

        let trace_scene_ops = riode::runtime::frame_trace::enabled();
        for (index, op) in self.batch.ops.iter().enumerate() {
            if trace_scene_ops {
                trace_op(
                    index,
                    op,
                    trace::RasterTrace {
                        sw: self.sw,
                        sh: self.sh,
                        active_layer: self.layers.stack.last().map(|layer| layer.slot),
                        next_layer: self.layers.stack.len(),
                        applied_scissor: last_scissor,
                        rect_vertices: &self.batch.rect_verts,
                        glyph_vertices: &self.batch.glyph_verts,
                    },
                );
            }
            match op {
                Op::BeginLayer {
                    region,
                    surface_region,
                    paint,
                } => {
                    drop(pass.take());
                    // A render pass starts with a full-target scissor; the parent pass's
                    // cached rectangle does not describe this newly opened layer pass.
                    last_scissor = None;
                    self.execute_begin_layer(
                        enc_ptr,
                        &mut root_layer_regions,
                        LayerRegions {
                            region,
                            surface_region,
                        },
                        paint,
                    );
                    let slot = self.layers.stack.last().unwrap().slot;
                    let layer_view = &self.layers.pool[slot].view;
                    // SAFETY: exclusive access to `enc_ptr` for this pass.
                    let mut p = unsafe {
                        (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("riode-wgpu-layer"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: layer_view,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: None,
                            occlusion_query_set: None,
                            timestamp_writes: None,
                        })
                    };

                    if (paint.shape.is_some()
                        || paint.surface.is_some()
                        || paint.underlay.is_some())
                        && apply_scissor_cached(
                            &mut p,
                            &Some(*region),
                            Some(slot),
                            ScissorState {
                                sw: self.sw,
                                sh: self.sh,
                                previous: &mut last_scissor,
                            },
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
                    pass = Some(unsafe { erase_pass(p) });
                    last_scissor = None;
                    last_pipeline = None;
                    last_group0 = None;
                    last_group1 = None;
                }
                Op::EndLayer {
                    start,
                    count,
                    scissor,
                    region: _,
                    surface_region,
                    paint,
                } => {
                    if paint
                        .after_children
                        .as_ref()
                        .is_some_and(|phase| !phase.is_empty())
                    {
                        let p = pass.as_mut().unwrap();
                        if apply_scissor_cached(
                            p,
                            &Some(*surface_region),
                            self.layers.stack.last().map(|layer| layer.slot),
                            ScissorState {
                                sw: self.sw,
                                sh: self.sh,
                                previous: &mut last_scissor,
                            },
                        ) {
                            runner.draw_after_children(self.materials, p, surface_region, paint);
                        }
                    }
                    drop(pass.take());
                    pass = self.execute_end_layer(
                        enc_ptr,
                        &runner,
                        &mut kept,
                        scissor,
                        surface_region,
                        paint,
                        *start,
                        *count,
                    );
                    last_scissor = None;
                    last_pipeline = None;
                    last_group0 = None;
                    last_group1 = None;
                }
                Op::BaseQuads { start, count } => {
                    let p = pass.as_mut().unwrap();
                    if last_scissor != Some((0, 0, self.sw, self.sh)) {
                        p.set_scissor_rect(0, 0, self.sw, self.sh);
                        last_scissor = Some((0, 0, self.sw, self.sh));
                    }
                    apply_pipeline_cached(p, &self.pipes.rect_replace_pipeline, &mut last_pipeline);
                    apply_bind_group_cached(p, 0, &self.buffers.ortho_bg, &mut last_group0);
                    p.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
                    p.draw(*start..*start + *count, 0..1);
                }
                Op::Glyphs {
                    start,
                    count,
                    scissor,
                    linear,
                } => {
                    let p = pass.as_mut().unwrap();
                    if apply_scissor_cached(
                        p,
                        scissor,
                        self.layers.stack.last().map(|layer| layer.slot),
                        ScissorState {
                            sw: self.sw,
                            sh: self.sh,
                            previous: &mut last_scissor,
                        },
                    ) {
                        apply_pipeline_cached(p, &self.pipes.glyph_pipeline, &mut last_pipeline);
                        apply_bind_group_cached(p, 0, &self.buffers.ortho_bg, &mut last_group0);
                        apply_bind_group_cached(
                            p,
                            1,
                            if *linear {
                                self.glyph_bg_linear
                            } else {
                                self.glyph_bg_nearest
                            },
                            &mut last_group1,
                        );
                        p.set_vertex_buffer(0, self.buffers.glyph_buf.slice(..));
                        p.draw(*start..*start + *count, 0..1);
                    }
                }
                Op::Images {
                    start,
                    count,
                    scissor,
                    bind,
                } => {
                    let p = pass.as_mut().unwrap();
                    if apply_scissor_cached(
                        p,
                        scissor,
                        self.layers.stack.last().map(|layer| layer.slot),
                        ScissorState {
                            sw: self.sw,
                            sh: self.sh,
                            previous: &mut last_scissor,
                        },
                    ) {
                        if let Some(img) = self.batch.image_binds.get(*bind as usize) {
                            apply_pipeline_cached(
                                p,
                                &self.pipes.image_pipeline,
                                &mut last_pipeline,
                            );
                            apply_bind_group_cached(p, 0, &self.buffers.ortho_bg, &mut last_group0);
                            apply_bind_group_cached(p, 1, &img.bind, &mut last_group1);
                            p.set_vertex_buffer(0, self.buffers.image_buf.slice(..));
                            p.draw(*start..*start + *count, 0..1);
                        }
                    }
                }
                Op::SurfaceDirect {
                    region,
                    underlay_region,
                    paint,
                    scissor,
                } => {
                    let p = pass.as_mut().unwrap();
                    if apply_scissor_cached(
                        p,
                        scissor,
                        self.layers.stack.last().map(|layer| layer.slot),
                        ScissorState {
                            sw: self.sw,
                            sh: self.sh,
                            previous: &mut last_scissor,
                        },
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
                        last_pipeline = None;
                        last_group0 = None;
                        last_group1 = None;
                    }
                }
            }
        }
        self.layers.stale_root_layers = root_layer_regions;
    }
}
