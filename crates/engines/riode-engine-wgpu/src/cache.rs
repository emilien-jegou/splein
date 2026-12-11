// Single responsibility: Retained per-chunk vertex cache for static content.
//
// Chunks whose content hash, clips, and raster scale are unchanged replay
// previously emitted vertices instead of re-walking commands and
// re-rasterizing glyphs. Translation-only chunks are stored relative to their
// base and shifted on replay. Glyph-bearing entries are additionally tied to the
// atlas generation: an atlas repack rewrites UVs, so stale glyph ranges are
// dropped while rect-only ranges survive.

#[allow(unused_imports)]
mod imports {
    pub(super) use crate::command::{Op, Placement, Placements};
    pub(super) use crate::image::ImageGpu;
    pub(super) use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};
    pub(super) use riode_core::foundation::{Point, ResolvedRect};
    pub(super) use riode_core::scene::chunk::{ChunkTag, SceneChunk};
    pub(super) use riode_core::scene::chunk_base;
    pub(super) use riode_core::scene::command::{hash_commands, transform_bits, SceneCommand};
    pub(super) use rustc_hash::FxHashMap;
    pub(super) use std::hash::{Hash, Hasher};
    pub(super) use std::sync::Arc;
}

use self::imports::*;

#[path = "cache/translate.rs"]
mod translate;
use crate::glyph::atlas::AtlasSlot;
use crate::image::ImageGpu;
use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};

#[path = "cache/weight.rs"]
mod weight;
use weight::{MAX_CHUNK_BYTES, MIN_CHUNKS};

fn rect_key<H: Hasher>(r: &ResolvedRect, h: &mut H) {
    r.x.to_bits().hash(h);
    r.y.to_bits().hash(h);
    r.width.to_bits().hash(h);
    r.height.to_bits().hash(h);
}

/// Identity of a chunk's emitted output: content + clips + scale, plus the
/// residual placement when it is not translation-only.
///
/// Translation-only chunks normalize their base translation out of the key and
/// store geometry relative to it; replay adds the live translation back. Other
/// placements stay in the key because cached ops and vertices contain
/// device-space geometry. (`scale_q16` alone is not enough: it quantizes for
/// the glyph atlas slot but would let a DPR change inside one bucket reuse
/// stale verts.)
pub(crate) fn chunk_key(
    chunk: &SceneChunk,
    scale_q16: u16,
    scale: f32,
    repaint_clip: Option<&ResolvedRect>,
) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    // The producer is part of the identity: an overlay chunk with the same content as a tree chunk
    // is still a different chunk (no node, no retained raster), and one producer's overlay must
    // never replay another's.
    std::mem::discriminant(&chunk.tag).hash(&mut h);
    if let ChunkTag::Overlay(producer) = chunk.tag {
        producer.hash(&mut h);
    }
    // Memoized at chunk finalization (N4); the fallback covers hand-built
    // chunks that bypassed `push_chunk` (tests, ad-hoc scenes).
    chunk
        .content_hash
        .unwrap_or_else(|| hash_commands(&chunk.commands))
        .hash(&mut h);
    let translation = chunk_translation(chunk);
    if translation.is_some() {
        // Translation-only placement: content and relative geometry identify
        // the cache entry. Replay adds the live translation back.
        0x5Au8.hash(&mut h);
    } else {
        transform_bits(&chunk.placement).hash(&mut h);
        chunk.abs_origin.x.to_bits().hash(&mut h);
        chunk.abs_origin.y.to_bits().hash(&mut h);
    }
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
        let rect = translation.map_or(clip.rect, |t| shift_rect(clip.rect, -t.x, -t.y));
        rect_key(&rect, &mut h);
    }
    repaint_clip.is_some().hash(&mut h);
    if let Some(clip) = repaint_clip {
        let rect = translation.map_or(*clip, |t| shift_rect(*clip, -t.x, -t.y));
        rect_key(&rect, &mut h);
    }
    h.finish()
}

/// Frame-global buffer bases captured when a chunk is lowered.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChunkBases {
    pub rect: u32,
    pub glyph: u32,
    pub path: u32,
    pub image: u32,
    pub image_bind: u32,
}

/// Device-space translation of a chunk when its base is translation-only.
pub(crate) fn chunk_translation(chunk: &SceneChunk) -> Option<Point> {
    let base = chunk_base(chunk);
    base.is_translation().then(|| Point::new(base.tx, base.ty))
}

fn shift_rect(rect: ResolvedRect, dx: f32, dy: f32) -> ResolvedRect {
    ResolvedRect::new(rect.x + dx, rect.y + dy, rect.width, rect.height)
}

fn shift_vertex(v: &mut [f32; 2], dx: f32, dy: f32) {
    v[0] += dx;
    v[1] += dy;
}

pub(crate) struct CachedChunk {
    pub rects: Vec<RectVertex>,
    pub glyphs: Vec<GlyphVertex>,
    pub paths: Vec<RectVertex>,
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
    pub atlas_slots: Vec<AtlasSlot>,
    /// Base translation when the entry stores translation-independent verts.
    translation: Option<Point>,
    /// The command stream the key was computed from.
    ///
    /// `hash_commands` names shared payloads by the address of their allocation where equal content
    /// cannot be re-derived cheaply — a `GlyphRun`, an image's bytes. A key that names an address
    /// therefore has to keep it unrecyclable: otherwise a later payload allocated into the freed
    /// block hashes into this key and replays this entry's verts over different pixels. The entry
    /// holds the stream, one refcount bump, and lets go with it.
    ///
    /// Paint chains are no longer why this exists: they hash by their passes' program descriptors
    /// (see `hash_chain`), which are statics and cannot be recycled.
    ///
    /// Never read: the field is the ownership, not a value.
    #[allow(dead_code)]
    retained: Arc<Vec<SceneCommand>>,
    last_frame: u64,
}

impl CachedChunk {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        rects: Vec<RectVertex>,
        glyphs: Vec<GlyphVertex>,
        paths: Vec<RectVertex>,
        images: Vec<ImageVertex>,
        image_binds: Vec<Arc<ImageGpu>>,
        ops: Vec<Op>,
        atlas_gen: u64,
        atlas_slots: Vec<AtlasSlot>,
        translation: Option<Point>,
        retained: Arc<Vec<SceneCommand>>,
    ) -> Self {
        let has_glyphs = !glyphs.is_empty();
        let mut rects = rects;
        let mut glyphs = glyphs;
        let mut paths = paths;
        let mut images = images;
        if let Some(t) = translation {
            for v in &mut rects {
                shift_vertex(&mut v.pos, -t.x, -t.y);
            }
            for v in &mut glyphs {
                shift_vertex(&mut v.pos, -t.x, -t.y);
            }
            for v in &mut paths {
                shift_vertex(&mut v.pos, -t.x, -t.y);
            }
            for v in &mut images {
                shift_vertex(&mut v.pos, -t.x, -t.y);
            }
        }
        Self {
            rects,
            glyphs,
            paths,
            images,
            image_binds,
            ops,
            atlas_gen,
            has_glyphs,
            atlas_slots,
            translation,
            retained,
            last_frame: 0,
        }
    }

    /// Appends the cached verts, shifting translation-normalized entries back
    /// into live device space.
    pub(crate) fn append(&self, verts: &mut ChunkVerts, translation: Option<Point>) {
        let t = match self.translation {
            Some(_) => translation.unwrap_or(Point::new(0.0, 0.0)),
            None => Point::new(0.0, 0.0),
        };
        for v in &self.rects {
            let mut v = *v;
            shift_vertex(&mut v.pos, t.x, t.y);
            verts.rects.push(v);
        }
        for v in &self.glyphs {
            let mut v = *v;
            shift_vertex(&mut v.pos, t.x, t.y);
            verts.glyphs.push(v);
        }
        for v in &self.paths {
            let mut v = *v;
            shift_vertex(&mut v.pos, t.x, t.y);
            verts.paths.push(v);
        }
        for v in &self.images {
            let mut v = *v;
            shift_vertex(&mut v.pos, t.x, t.y);
            verts.images.push(v);
        }
    }

    fn is_live(&self, atlas_gen: u64) -> bool {
        !self.has_glyphs || self.atlas_gen == atlas_gen
    }
}

/// The four live vertex buffers one replay appends to: disjoint field
/// borrows of one batch, grouped so a replay's signature stays two arguments.
pub(crate) struct ChunkVerts<'a> {
    pub rects: &'a mut Vec<RectVertex>,
    pub glyphs: &'a mut Vec<GlyphVertex>,
    pub paths: &'a mut Vec<RectVertex>,
    pub images: &'a mut Vec<ImageVertex>,
}

/// Content-addressed chunk vertex store.
#[derive(Default)]
pub(crate) struct ChunkCache {
    map: FxHashMap<u64, CachedChunk>,
    /// Sum of [`CachedChunk::retained_bytes`] over `map`, kept as entries come and go rather than
    /// recomputed: eviction reads it on every insert.
    retained: usize,
    frame: u64,
    pub hits: u64,
    pub misses: u64,
}

impl ChunkCache {
    pub(crate) fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// A hit, unless `reference` says this renderer makes no opinions: a replayed chunk is the
    /// compile cache's guess about a frame, and the reference arm does not guess.
    pub(crate) fn get(&mut self, key: u64, atlas_gen: u64, reference: bool) -> Option<&CachedChunk> {
        if reference {
            self.misses += 1;
            return None;
        }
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
        let chunk_retained = chunk.retained_bytes();
        if let Some(replaced) = self.map.insert(key, chunk) {
            self.retained = self.retained.saturating_sub(replaced.retained_bytes());
        }
        self.misses += 1;
        self.retained += chunk_retained;
        // Evict by bytes, oldest frame first, and stop at the floor whatever the sizes are.
        while self.retained > MAX_CHUNK_BYTES && self.map.len() > MIN_CHUNKS {
            let Some(victim) = self
                .map
                .iter()
                .min_by_key(|(_, c)| c.last_frame)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some(gone) = self.map.remove(&victim) {
                self.retained = self.retained.saturating_sub(gone.retained_bytes());
            }
        }
    }

    /// Drops all retained chunks (e.g. on resize: baked device-px verts
    /// are stale at the new size). Atlas and glyph state are unaffected.
    pub(crate) fn clear(&mut self) {
        self.map.clear();
        self.retained = 0;
    }

    /// Entries retained, for the probes that compare a count-based cap against the byte budget.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    /// Bytes of chunk geometry retained right now: the number the budget bounds and the report
    /// prints. Counted by the cache itself so a probe can assert it without walking the map.
    pub(crate) fn retained_bytes(&self) -> usize {
        self.retained
    }
}

#[path = "cache/ops.rs"]
mod ops;

#[cfg(test)]
#[path = "cache/tests.rs"]
mod tests;
