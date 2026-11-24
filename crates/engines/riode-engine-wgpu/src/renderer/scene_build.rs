use std::time::Instant;

use riode::foundation::{DamageRegion, ResolvedRect};
use riode::scene::scene::Scene;

use crate::cache::{chunk_key, CachedChunk, ChunkCache};
use crate::command::{Batch, ChunkResources};

use super::WgpuRenderer;

fn replay_cached_chunk(batch: &mut Batch, cached: &CachedChunk) {
    let rect_base = batch.rect_verts.len() as u32;
    let glyph_base = batch.glyph_verts.len() as u32;
    let image_base = batch.image_verts.len() as u32;
    let image_bind_base = batch.image_binds.len() as u32;

    cached.append_rebased(
        0.0,
        0.0,
        &mut batch.rect_verts,
        &mut batch.glyph_verts,
        &mut batch.image_verts,
    );
    batch.image_binds.extend(cached.image_binds.iter().cloned());
    batch.ops.extend(
        cached
            .ops
            .iter()
            .map(|op| ChunkCache::rebased(op, rect_base, glyph_base, image_base, image_bind_base)),
    );
}

impl WgpuRenderer {
    pub(super) fn rasterize_chunks(
        &mut self,
        scene: &Scene,
        damage: &DamageRegion,
        stale: &[ResolvedRect],
        clear: bool,
        repaint: &DamageRegion,
        measure_renderer_timing: bool,
    ) -> Option<u64> {
        let viewport = ResolvedRect::new(
            0.0,
            0.0,
            self.gpu.config.width as f32 / self.scale,
            self.gpu.config.height as f32 / self.scale,
        );
        let scene_build_started = measure_renderer_timing.then(Instant::now);
        for (index, chunk) in scene.chunks.iter().enumerate() {
            let in_viewport = chunk.bounds.overlaps(&viewport);
            if !in_viewport {
                riode::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected=false reason=viewport bounds={:?}",
                        chunk.trace_owner, chunk.bounds,
                    ),
                );
                continue;
            }

            let (hits_damage, hits_stale) = if clear {
                (false, false)
            } else {
                let hits_damage = damage.rects().iter().any(|d| chunk.bounds.overlaps(d));
                let hits_stale = stale.iter().any(|s| {
                    let s_logical = ResolvedRect::new(
                        s.x / self.scale,
                        s.y / self.scale,
                        s.width / self.scale,
                        s.height / self.scale,
                    );
                    chunk.bounds.overlaps(&s_logical)
                });
                (hits_damage, hits_stale)
            };
            let selected = clear || hits_damage || hits_stale;
            if riode::runtime::frame_trace::enabled() {
                let (materials, glyphs, images) = chunk.commands.iter().fold(
                    (0usize, 0usize, 0usize),
                    |(materials, glyphs, images), cmd| match cmd {
                        riode::scene::SceneCommand::DrawSurface { .. } => {
                            (materials + 1, glyphs, images)
                        }
                        riode::scene::SceneCommand::DrawGlyphs { .. } => {
                            (materials, glyphs + 1, images)
                        }
                        riode::scene::SceneCommand::DrawImage { .. } => {
                            (materials, glyphs, images + 1)
                        }
                        _ => (materials, glyphs, images),
                    },
                );
                riode::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected={selected} clear={clear} damage={hits_damage} stale={hits_stale} fresh={} bounds={:?} clips={:?} draws=(mat:{materials},glyph:{glyphs},image:{images})",
                        chunk.trace_owner,
                        chunk.fresh,
                        chunk.bounds,
                        chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
                    ),
                );
            }
            if !selected {
                continue;
            }

            let repaint_clips: Vec<Option<ResolvedRect>> = if clear {
                vec![None]
            } else {
                repaint
                    .rects()
                    .iter()
                    .filter_map(|rect| {
                        let clip = chunk.bounds.intersect(rect);
                        (!clip.is_empty()).then_some(Some(clip))
                    })
                    .collect()
            };
            for repaint_clip in repaint_clips {
                self.batch.begin_chunk();
                if let Some(clip) = repaint_clip.as_ref() {
                    self.batch.push_clip_device(clip);
                }
                for clip in chunk.inherited_clips.iter() {
                    self.batch.push_clip_device(&clip.rect);
                }

                let scale_q16 =
                    (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
                let key = chunk_key(chunk, scale_q16, repaint_clip.as_ref());
                let cached = self.chunks.get(key, self.atlas.generation());
                if let Some(cached) = cached {
                    replay_cached_chunk(&mut self.batch, cached);
                } else {
                    let rect_start = self.batch.rect_verts.len();
                    let glyph_start = self.batch.glyph_verts.len();
                    let image_start = self.batch.image_verts.len();
                    let bind_start = self.batch.image_binds.len();
                    let op_start = self.batch.ops.len();
                    self.batch.emit_chunk(
                        &riode::scene::chunk_base(chunk),
                        &chunk.commands,
                        ChunkResources {
                            raster: &self.raster,
                            atlas: &mut self.atlas,
                            queue: &self.gpu.queue,
                            device: &self.gpu.device,
                            images: &mut self.images,
                        },
                    );
                    let cached = CachedChunk::new(
                        self.batch.rect_verts[rect_start..].to_vec(),
                        self.batch.glyph_verts[glyph_start..].to_vec(),
                        self.batch.image_verts[image_start..].to_vec(),
                        self.batch.image_binds[bind_start..].to_vec(),
                        self.batch.ops[op_start..]
                            .iter()
                            .map(|op| {
                                ChunkCache::localized(
                                    op,
                                    rect_start as u32,
                                    glyph_start as u32,
                                    image_start as u32,
                                    bind_start as u32,
                                )
                            })
                            .collect(),
                        self.atlas.generation(),
                        chunk.abs_origin,
                        self.scale,
                        true,
                    );
                    self.chunks.insert(key, cached);
                }
                for _ in chunk.inherited_clips.iter() {
                    self.batch.clip.pop();
                }
                if repaint_clip.is_some() {
                    self.batch.clip.pop();
                }
            }
        }
        let scene_build_ns = scene_build_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64);
        scene_build_ns
    }
}
