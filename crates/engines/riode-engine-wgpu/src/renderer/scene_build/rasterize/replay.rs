// Responsibility: Emits or replays selected chunks under repaint clips.

use super::super::super::imports::*;
use super::super::super::WgpuRenderer;
use super::super::replay_cached_chunk;

impl WgpuRenderer {
    /// Emits a chunk once per frame, then draws it under each damage scissor.
    ///
    /// Every chunk is emitted clip-free and cached under a clip-free key; each
    /// repaint clip is then applied to the cached scissor stream at replay
    /// (`clip_op` narrows every op's scissor, layer pairs included). A layer's
    /// region, content and composite bounds are device-space facts about the
    /// box, not about the damage, so a clip-free stream replays under any clip.
    pub(super) fn rasterize_one(
        &mut self,
        chunk: &riode_core::scene::SceneChunk,
        clips: &[Option<ResolvedRect>],
    ) {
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
        if self
            .chunks
            .get(key, self.atlas.generation(), self.reference)
            .is_some()
        {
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
        let cached = self
            .chunks
            .get(key, self.atlas.generation(), self.reference);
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
        if let Some(cached) = self
            .chunks
            .get(key, self.atlas.generation(), self.reference)
        {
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
        ResolvedRect::builder()
            .x(rect.x * self.scale)
            .y(rect.y * self.scale)
            .width(rect.width * self.scale)
            .height(rect.height * self.scale)
            .build()
    }
}
