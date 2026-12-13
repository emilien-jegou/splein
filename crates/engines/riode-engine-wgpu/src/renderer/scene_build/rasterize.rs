// Responsibility: Chunk selection, one-shot emission, and per-scissor replay.

use std::time::Instant;

use super::super::imports::*;
use super::super::WgpuRenderer;
use super::damage::{reads_beyond_its_output, repaint_clips, trace_chunk, ChunkTrace};
use super::replay_cached_chunk;

/// Frame-level rasterization intent.
pub(crate) struct RasterOptions<'a> {
    pub clear: bool,
    pub repaint: &'a DamageRegion,
    pub measure_renderer_timing: bool,
}

impl WgpuRenderer {
    pub(crate) fn rasterize_chunks(
        &mut self,
        scene: &Scene,
        stale: &[ResolvedRect],
        options: RasterOptions<'_>,
        coverage: &mut FrameCoverage,
    ) -> Option<u64> {
        let RasterOptions {
            clear,
            repaint,
            measure_renderer_timing,
        } = options;
        // The logical surface, which is `target / scale` at every factor — the same expression
        // `FrameCoverage` is built from, so the rect a chunk is culled against and the rect its
        // damage is clipped to are one rect. `config` is the *window*, and `scale` already carries
        // the supersampling factor, so dividing the window by it shortened this viewport by exactly
        // `render_scale` and culled everything past the halfway point at a factor of two.
        let viewport = ResolvedRect::new(
            0.0,
            0.0,
            self.gpu.target.0 as f32 / self.scale,
            self.gpu.target.1 as f32 / self.scale,
        );
        let scene_build_started = measure_renderer_timing.then(Instant::now);

        // Tile index: chunks that survive viewport culling are bucketed by
        // screen tile, so damage selection queries a few tiles instead of
        // testing every chunk against every damage rect. Tile hits are
        // conservative; each candidate is then probed precisely.
        let (hits_damage, hits_stale) = if clear {
            (vec![false; scene.len()], vec![false; scene.len()])
        } else {
            self.chunk_hits(scene, stale, repaint, viewport)
        };

        for (index, chunk) in scene.iter().enumerate() {
            if !chunk.bounds.overlaps(&viewport) {
                riode_core::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected=false reason=viewport bounds={:?}",
                        chunk.trace_owner, chunk.bounds,
                    ),
                );
                continue;
            }
            let hit_damage = hits_damage[index];
            let hit_stale = hits_stale[index];
            let selected = clear || hit_damage || hit_stale;
            trace_chunk(
                index,
                chunk,
                ChunkTrace {
                    selected,
                    clear,
                    hits_damage: hit_damage,
                    hits_stale: hit_stale,
                },
            );
            if !selected {
                continue;
            }
            let clips = repaint_clips(chunk, repaint, clear);
            riode_core::runtime::frame_trace::event(
                "raster.clip",
                format_args!(
                    "index={index} bounds={:?} inherited={:?} repaint={:?} clips={:?} distance={}",
                    chunk.bounds,
                    chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
                    repaint.rects(),
                    clips,
                    reads_beyond_its_output(chunk),
                ),
            );
            coverage.record_chunk(chunk, &clips);
            self.rasterize_one(chunk, &clips);
        }
        scene_build_started.map(|started| counts::nanos(started.elapsed().as_nanos()))
    }

    /// Which chunks the damage and the stale rects touch, one flag each.
    ///
    /// Tile index: chunks that survive viewport culling are bucketed by screen tile, so damage
    /// selection queries a few tiles instead of testing every chunk against every damage rect.
    /// Tile hits are conservative; each candidate is then probed precisely. A `clear` frame
    /// selects everything, so the caller does not ask.
    fn chunk_hits(
        &mut self,
        scene: &Scene,
        stale: &[ResolvedRect],
        repaint: &DamageRegion,
        viewport: ResolvedRect,
    ) -> (Vec<bool>, Vec<bool>) {
        let mut hits_damage = vec![false; scene.len()];
        let mut hits_stale = vec![false; scene.len()];
        let tile_index = self.selection.resolve(scene, viewport);
        let stale_logical: Vec<ResolvedRect> = stale
            .iter()
            .map(|rect| {
                ResolvedRect::new(
                    rect.x / self.scale,
                    rect.y / self.scale,
                    rect.width / self.scale,
                    rect.height / self.scale,
                )
            })
            .collect();
        // Clipped to the window: damage outside it cannot be drawn, and feeding a
        // 200 000 px scroll item's rect to the mask is what produced an
        // unenumerable one. The mask's overflow flag is the backstop, not the rule.
        let damage_tiles =
            TileMask::from_rects(repaint.rects().iter().filter_map(|r| clip(*r, viewport)));
        let stale_tiles =
            TileMask::from_rects(stale_logical.iter().filter_map(|r| clip(*r, viewport)));
        let mut candidates = Vec::new();
        tile_index.query_into(&damage_tiles, &mut candidates);
        for &chunk in &candidates {
            let chunk = chunk as usize;
            if !hits_damage[chunk] {
                hits_damage[chunk] = repaint
                    .rects()
                    .iter()
                    .any(|rect| scene[chunk].bounds.overlaps(rect));
            }
        }
        candidates.clear();
        tile_index.query_into(&stale_tiles, &mut candidates);
        for chunk in candidates {
            let chunk = chunk as usize;
            if !hits_stale[chunk] {
                hits_stale[chunk] = stale_logical
                    .iter()
                    .any(|rect| scene[chunk].bounds.overlaps(rect));
            }
        }
        (hits_damage, hits_stale)
    }

    /// Emits a chunk once per frame, then draws it under each damage scissor.
    ///
    /// Every chunk is emitted clip-free and cached under a clip-free key; each
    /// repaint clip is then applied to the cached scissor stream at replay
    /// (`clip_op` narrows every op's scissor, layer pairs included). A layer's
    /// region, content and composite bounds are device-space facts about the
    /// box, not about the damage, so a clip-free stream replays under any clip.
    fn rasterize_one(&mut self, chunk: &riode_core::scene::SceneChunk, clips: &[Option<ResolvedRect>]) {
        if clips.is_empty() {
            return;
        }

        let scale_q16 = texel::q16(crate::glyph::quantize_raster_scale(self.scale));
        let translation = chunk_translation(chunk);
        let key = chunk_key(chunk, scale_q16, self.scale, None);
        let device_clips: Vec<Option<ResolvedRect>> = clips
            .iter()
            .map(|clip| clip.map(|rect| self.device_clip(rect)))
            .collect();

        // A full rebuild needs no damage scissor; the clip-free arm emits directly rather than
        // paying for a speculative emit + replay.
        let clip_free = device_clips.len() == 1 && device_clips[0].is_none();

        // The cache holds the clip-free stream, so one entry serves every clip — including the
        // no-clip case. Asking here rather than only on the clipped path is what keeps a
        // damage-only frame a *replay*: the clip-free arm used to re-emit the chunk from scratch
        // on every frame that selected it, re-walking its commands and re-rasterizing its glyphs.
        // A chunk whose layers read beyond their own output takes that arm (see
        // `reads_beyond_its_output`), so without this the most expensive chunks in a scene were
        // also the ones re-lowered most often.
        if self.chunks.get(key, self.atlas.generation(), self.reference).is_some() {
            for clip in device_clips {
                self.replay_cached(key, translation, clip);
            }
            return;
        }

        if clip_free {
            self.emit_clip_free_chunk(chunk, key, translation);
            return;
        }

        let checkpoint = self.batch.checkpoint();
        let cached = self.emit_clip_free_chunk(chunk, key, translation);
        if cached {
            self.batch.truncate(checkpoint);
            for clip in device_clips {
                self.replay_cached(key, translation, clip);
            }
        } else {
            // The atlas repacked during emission, so the stream was not
            // retained. Roll it back and fall back to per-clip emission.
            self.batch.truncate(checkpoint);
            for clip in clips {
                self.rasterize_one_clip(chunk, *clip);
            }
        }
    }

    /// Replays or freshly emits one chunk clipped to one repaint region.
    fn rasterize_one_clip(
        &mut self,
        chunk: &riode_core::scene::SceneChunk,
        repaint_clip: Option<ResolvedRect>,
    ) {
        self.batch.begin_chunk(chunk.fresh);
        if let Some(clip) = repaint_clip.as_ref() {
            self.batch.push_clip_device(clip);
        }
        for clip in chunk.inherited_clips.iter() {
            self.batch.push_clip_device(&clip.rect);
        }

        let scale_q16 = texel::q16(crate::glyph::quantize_raster_scale(self.scale));
        let key = chunk_key(chunk, scale_q16, self.scale, repaint_clip.as_ref());
        let translation = chunk_translation(chunk);
        let cached = self.chunks.get(key, self.atlas.generation(), self.reference);
        if let Some(cached) = cached {
            replay_cached_chunk(
                &mut self.batch,
                cached,
                &mut self.atlas,
                &mut self.images,
                translation,
                None,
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

    /// Emits one chunk without a repaint scissor, retaining it for replay.
    /// Returns whether the stream was cached.
    fn emit_clip_free_chunk(
        &mut self,
        chunk: &riode_core::scene::SceneChunk,
        key: u64,
        translation: Option<Point>,
    ) -> bool {
        self.batch.begin_chunk(chunk.fresh);
        for clip in chunk.inherited_clips.iter() {
            self.batch.push_clip_device(&clip.rect);
        }
        let cached = self.emit_and_cache_chunk(chunk, key, translation);
        for _ in chunk.inherited_clips.iter() {
            self.batch.clip.pop();
        }
        cached
    }

    fn replay_cached(&mut self, key: u64, translation: Option<Point>, clip: Option<ResolvedRect>) {
        if let Some(cached) = self.chunks.get(key, self.atlas.generation(), self.reference) {
            replay_cached_chunk(
                &mut self.batch,
                cached,
                &mut self.atlas,
                &mut self.images,
                translation,
                clip,
            );
        }
    }

    /// Converts a logical repaint clip to the device space cached ops use.
    fn device_clip(&self, rect: ResolvedRect) -> ResolvedRect {
        ResolvedRect::new(
            rect.x * self.scale,
            rect.y * self.scale,
            rect.width * self.scale,
            rect.height * self.scale,
        )
    }
}

/// The part of `rect` inside `viewport`, or `None` when it lies entirely outside.
fn clip(rect: ResolvedRect, viewport: ResolvedRect) -> Option<ResolvedRect> {
    let x = rect.x.max(viewport.x);
    let y = rect.y.max(viewport.y);
    let right = (rect.x + rect.width).min(viewport.x + viewport.width);
    let bottom = (rect.y + rect.height).min(viewport.y + viewport.height);
    (right > x && bottom > y).then(|| ResolvedRect::new(x, y, right - x, bottom - y))
}
