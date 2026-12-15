// Responsibility: Emits one chunk and retains its localized vertex/op stream.

use super::super::imports::*;
use super::super::WgpuRenderer;

impl WgpuRenderer {
    pub(crate) fn emit_and_cache_chunk(
        &mut self,
        chunk: &riode_core::scene::SceneChunk,
        key: u64,
        translation: Option<Point>,
    ) -> bool {
        let rect_start = self.batch.rect_verts.len();
        let glyph_start = self.batch.glyph_verts.len();
        let path_start = self.batch.path_verts.len();
        let image_start = self.batch.image_verts.len();
        let bind_start = self.batch.image_binds.len();
        let op_start = self.batch.ops.len();
        let atlas_start = self.batch.atlas_slots.len();
        // A repack moves every live cell, and it happens between frames only — `insert` refuses a
        // glyph rather than relocating a page this frame is still baking into. The generation is
        // still read either side of emission: it is the assertion that the stream just built was
        // baked against the layout the cache will replay it with, and a chunk retained under a
        // superseded generation would serve dead UVs forever.
        let atlas_gen = self.atlas.generation();
        self.batch.emit_chunk(
            &riode_core::scene::chunk_base(chunk),
            // Rotated/skewed placements bake geometry at emit time; only
            // translation-only layers can reuse a retained raster.
            if chunk_translation(chunk).is_some() {
                chunk.content_hash.unwrap_or(0)
            } else {
                0
            },
            chunk.layer_id,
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
            return false;
        }
        // The bake below copies the ops as they stand, and the fold's open run is not one of them
        // yet: its placements reach the op in `plan`, after this snapshot. Sealing here is what
        // keeps a cache hit's op stream equal to the live one.
        self.batch.seal_fold();
        let cached = CachedChunk::new(
            self.batch.rect_verts[rect_start..].to_vec(),
            self.batch.glyph_verts[glyph_start..].to_vec(),
            self.batch.path_verts[path_start..].to_vec(),
            self.batch.image_verts[image_start..].to_vec(),
            self.batch.image_binds[bind_start..].to_vec(),
            self.batch.ops[op_start..]
                .iter()
                .map(|op| {
                    ChunkCache::localized(
                        op,
                        ChunkBases {
                            rect: counts::fitted(rect_start),
                            glyph: counts::fitted(glyph_start),
                            path: counts::fitted(path_start),
                            image: counts::fitted(image_start),
                            image_bind: counts::fitted(bind_start),
                        },
                        translation,
                    )
                })
                .collect(),
            atlas_gen,
            self.batch.atlas_slots[atlas_start..].to_vec(),
            translation,
            chunk.commands.clone(),
        );
        self.chunks.insert(key, cached);
        true
    }
}
