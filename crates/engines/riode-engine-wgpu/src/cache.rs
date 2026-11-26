// Single responsibility: Retained per-chunk vertex cache for static content.
//
// Chunks whose content hash, placement, clips, and raster scale are unchanged
// replay previously emitted vertices instead of re-walking commands and
// re-rasterizing glyphs. Glyph-bearing entries are additionally tied to the
// atlas generation: an atlas repack rewrites UVs, so stale glyph ranges are
// dropped while rect-only ranges survive.

use riode::foundation::ResolvedRect;
use riode::scene::chunk::SceneChunk;
use riode::scene::command::{hash_commands, transform_bits};
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::command::Op;
use crate::image::ImageGpu;
use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};

/// Cap on retained chunks; eviction drops the least-recently-used frame.
const MAX_CHUNKS: usize = 512;

fn rect_key<H: Hasher>(r: &ResolvedRect, h: &mut H) {
    r.x.to_bits().hash(h);
    r.y.to_bits().hash(h);
    r.width.to_bits().hash(h);
    r.height.to_bits().hash(h);
}

/// Identity of a chunk's emitted output: content + placement + clips + scale.
///
/// Replay is exact-placement: origin, repaint clip, and the exact device scale
/// are part of identity because cached ops and vertices contain device-space
/// geometry. (`scale_q16` alone is not enough: it quantizes for the glyph
/// atlas slot but would let a DPR change inside one bucket reuse stale verts.)
pub(crate) fn chunk_key(
    chunk: &SceneChunk,
    scale_q16: u16,
    scale: f32,
    repaint_clip: Option<&ResolvedRect>,
) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    // Memoized at chunk finalization (N4); the fallback covers hand-built
    // chunks that bypassed `push_chunk` (tests, ad-hoc scenes).
    chunk
        .content_hash
        .unwrap_or_else(|| hash_commands(&chunk.commands))
        .hash(&mut h);
    transform_bits(&chunk.placement).hash(&mut h);
    // Ops include device-space regions and scissors (notably material draws),
    // so this first replay path is placement-specific. Translation rebasing
    // can be enabled only after every op's spatial fields are rebased too.
    chunk.abs_origin.x.to_bits().hash(&mut h);
    chunk.abs_origin.y.to_bits().hash(&mut h);
    scale_q16.hash(&mut h);
    scale.to_bits().hash(&mut h);
    // NOTE: the old key mixed the baseline Y-snap flag in here. Under the
    // split, that policy lives in the shaping stack and reaches the renderer
    // THROUGH the commanded offsets — which the content hash above already
    // covers — so a toggle produces a new content hash and a new key without
    // this bit. No path exists where commands are identical but correct
    // verts differ.
    chunk.inherited_clips.len().hash(&mut h);
    for clip in chunk.inherited_clips.iter() {
        rect_key(&clip.rect, &mut h);
    }
    repaint_clip.is_some().hash(&mut h);
    if let Some(clip) = repaint_clip {
        rect_key(clip, &mut h);
    }
    h.finish()
}

pub(crate) struct CachedChunk {
    pub rects: Vec<RectVertex>,
    pub glyphs: Vec<GlyphVertex>,
    pub images: Vec<ImageVertex>,
    /// GPU textures for this chunk's image ops, Arc-held so replay stays
    /// valid past LRU eviction from the ImageCache map.
    pub image_binds: Vec<Arc<ImageGpu>>,
    /// Ops with starts relative to the range beginnings (rebase on replay).
    pub ops: Vec<Op>,
    pub atlas_gen: u64,
    pub has_glyphs: bool,
    /// Atlas slots referenced by this chunk, touched on replay so copied text
    /// stays hot in the glyph atlas LRU.
    pub atlas_slots: Vec<crate::glyph::atlas::AtlasSlot>,
    last_frame: u64,
}

impl CachedChunk {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        rects: Vec<RectVertex>,
        glyphs: Vec<GlyphVertex>,
        images: Vec<ImageVertex>,
        image_binds: Vec<Arc<ImageGpu>>,
        ops: Vec<Op>,
        atlas_gen: u64,
        atlas_slots: Vec<crate::glyph::atlas::AtlasSlot>,
    ) -> Self {
        let has_glyphs = !glyphs.is_empty();
        Self {
            rects,
            glyphs,
            images,
            image_binds,
            ops,
            atlas_gen,
            has_glyphs,
            atlas_slots,
            last_frame: 0,
        }
    }

    /// Appends the cached verts at their baked device positions.
    ///
    /// Replay is exact-placement (see [`chunk_key`]), so no translation is
    /// applied: positions, scissors, and UVs are all valid as stored.
    pub(crate) fn append(
        &self,
        rects: &mut Vec<RectVertex>,
        glyphs: &mut Vec<GlyphVertex>,
        images: &mut Vec<ImageVertex>,
    ) {
        rects.extend_from_slice(&self.rects);
        glyphs.extend_from_slice(&self.glyphs);
        images.extend_from_slice(&self.images);
    }

    fn is_live(&self, atlas_gen: u64) -> bool {
        !self.has_glyphs || self.atlas_gen == atlas_gen
    }
}

/// Content-addressed chunk vertex store.
#[derive(Default)]
pub(crate) struct ChunkCache {
    map: FxHashMap<u64, CachedChunk>,
    frame: u64,
    pub hits: u64,
    pub misses: u64,
}

impl ChunkCache {
    pub(crate) fn next_frame(&mut self) {
        self.frame += 1;
    }

    pub(crate) fn get(&mut self, key: u64, atlas_gen: u64) -> Option<&CachedChunk> {
        let f = self.frame;
        let e = self.map.get_mut(&key)?;
        if !e.is_live(atlas_gen) {
            self.map.remove(&key);
            self.misses += 1;
            return None;
        }
        e.last_frame = f;
        self.hits += 1;
        Some(e)
    }

    pub(crate) fn insert(&mut self, key: u64, mut chunk: CachedChunk) {
        chunk.last_frame = self.frame;
        self.map.insert(key, chunk);
        self.misses += 1;
        if self.map.len() > MAX_CHUNKS {
            // Evict the stalest frame; a linear scan only runs on overflow.
            if let Some(victim) = self
                .map
                .iter()
                .min_by_key(|(_, c)| c.last_frame)
                .map(|(k, _)| *k)
            {
                self.map.remove(&victim);
            }
        }
    }

    /// Drops all retained chunks (e.g. on resize: baked device-px verts
    /// are stale at the new size). Atlas and glyph state are unaffected.
    pub(crate) fn clear(&mut self) {
        self.map.clear();
    }

    /// Drops all glyph-bearing entries (e.g. after an atlas repack —
    /// normally handled lazily via `is_live`, this is the eager path).
    pub(crate) fn clear_glyphs(&mut self) {
        self.map.retain(|_, c| !c.has_glyphs);
    }

    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[path = "cache/ops.rs"]
mod ops;
