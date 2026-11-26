use std::time::Instant;

use super::imports::*;

#[path = "scene_build/damage.rs"]
mod damage;
use super::WgpuRenderer;
use crate::cache::{chunk_translation, ChunkBases};
use damage::{damage_hits, repaint_clips, trace_chunk, ChunkTrace};
use riode::foundation::Point;

fn replay_cached_chunk(
    batch: &mut Batch,
    cached: &CachedChunk,
    atlas: &mut GlyphAtlas,
    images: &mut ImageCache,
    translation: Option<Point>,
) {
    let rect_base = batch.rect_verts.len() as u32;
    let glyph_base = batch.glyph_verts.len() as u32;
    let image_base = batch.image_verts.len() as u32;
    let image_bind_base = batch.image_binds.len() as u32;

    // Keep replayed glyph cells and image textures hot in their LRUs.
    for slot in &cached.atlas_slots {
        atlas.touch(*slot);
    }
    for image in &cached.image_binds {
        images.touch(image.key);
    }
    cached.append(
        &mut batch.rect_verts,
        &mut batch.glyph_verts,
        &mut batch.image_verts,
        translation,
    );
    batch.image_binds.extend(cached.image_binds.iter().cloned());
    batch.ops.extend(cached.ops.iter().map(|op| {
        ChunkCache::rebased(
            op,
            ChunkBases {
                rect: rect_base,
                glyph: glyph_base,
                image: image_base,
                image_bind: image_bind_base,
            },
            translation,
        )
    }));
}

/// Frame-level rasterization intent.
pub(super) struct RasterOptions<'a> {
    pub clear: bool,
    pub repaint: &'a DamageRegion,
    pub measure_renderer_timing: bool,
}

impl WgpuRenderer {
    pub(super) fn rasterize_chunks(
        &mut self,
        scene: &Scene,
        damage: &DamageRegion,
        stale: &[ResolvedRect],
        options: RasterOptions<'_>,
    ) -> Option<u64> {
        let RasterOptions {
            clear,
            repaint,
            measure_renderer_timing,
        } = options;
        let viewport = ResolvedRect::new(
            0.0,
            0.0,
            self.gpu.config.width as f32 / self.scale,
            self.gpu.config.height as f32 / self.scale,
        );
        let scene_build_started = measure_renderer_timing.then(Instant::now);
        for (index, chunk) in scene.chunks.iter().enumerate() {
            if !chunk.bounds.overlaps(&viewport) {
                riode::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected=false reason=viewport bounds={:?}",
                        chunk.trace_owner, chunk.bounds,
                    ),
                );
                continue;
            }
            let (hits_damage, hits_stale) = damage_hits(chunk, damage, stale, self.scale, clear);
            let selected = clear || hits_damage || hits_stale;
            trace_chunk(
                index,
                chunk,
                ChunkTrace {
                    selected,
                    clear,
                    hits_damage,
                    hits_stale,
                },
            );
            if !selected {
                continue;
            }
            for repaint_clip in repaint_clips(chunk, repaint, clear) {
                self.rasterize_one(chunk, repaint_clip);
            }
        }
        scene_build_started.map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64)
    }

    /// Replays or freshly emits one chunk clipped to one repaint region.
    fn rasterize_one(
        &mut self,
        chunk: &riode::scene::SceneChunk,
        repaint_clip: Option<ResolvedRect>,
    ) {
        self.batch.begin_chunk(chunk.fresh);
        if let Some(clip) = repaint_clip.as_ref() {
            self.batch.push_clip_device(clip);
        }
        for clip in chunk.inherited_clips.iter() {
            self.batch.push_clip_device(&clip.rect);
        }

        let scale_q16 = (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
        let key = chunk_key(chunk, scale_q16, self.scale, repaint_clip.as_ref());
        let translation = chunk_translation(chunk);
        let cached = self.chunks.get(key, self.atlas.generation());
        if let Some(cached) = cached {
            replay_cached_chunk(
                &mut self.batch,
                cached,
                &mut self.atlas,
                &mut self.images,
                translation,
            );
        } else {
            self.emit_and_cache_chunk(chunk, key, translation);
        }

        for _ in chunk.inherited_clips.iter() {
            self.batch.clip.pop();
        }
        if repaint_clip.is_some() {
            self.batch.clip.pop();
        }
    }

    fn emit_and_cache_chunk(
        &mut self,
        chunk: &riode::scene::SceneChunk,
        key: u64,
        translation: Option<Point>,
    ) {
        let rect_start = self.batch.rect_verts.len();
        let glyph_start = self.batch.glyph_verts.len();
        let image_start = self.batch.image_verts.len();
        let bind_start = self.batch.image_binds.len();
        let op_start = self.batch.ops.len();
        let atlas_start = self.batch.atlas_slots.len();
        // A repack can happen mid-emission (`insert` when the atlas shelf is
        // full) and moves every live cell, invalidating UVs already baked into
        // this chunk's vertices. The chunk is still drawn this frame (nothing
        // can rewrite it), but it must not be retained under the post-repack
        // generation: replaying it later would serve dead UVs forever.
        let atlas_gen = self.atlas.generation();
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
        if self.atlas.generation() != atlas_gen {
            return;
        }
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
                        ChunkBases {
                            rect: rect_start as u32,
                            glyph: glyph_start as u32,
                            image: image_start as u32,
                            image_bind: bind_start as u32,
                        },
                        translation,
                    )
                })
                .collect(),
            atlas_gen,
            self.batch.atlas_slots[atlas_start..].to_vec(),
            translation,
        );
        self.chunks.insert(key, cached);
    }
}
