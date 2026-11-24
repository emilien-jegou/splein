// Single responsibility: Retained per-chunk vertex cache for static content.
//
// Chunks whose content hash, placement, clips, and raster scale are unchanged
// replay previously emitted vertices instead of re-walking commands and
// re-rasterizing glyphs. Glyph-bearing entries are additionally tied to the
// atlas generation: an atlas repack rewrites UVs, so stale glyph ranges are
// dropped while rect-only ranges survive.

use riode::foundation::{Point, ResolvedRect};
use riode::scene::chunk::SceneChunk;
use riode::scene::command::{hash_commands, transform_bits, SceneCommand};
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
/// This first replay path is exact-placement: origin and repaint clip are part
/// of identity because cached ops contain device-space regions and scissors.
/// [`CachedChunk::rebase_for`] supports future translated vertex replay, but
/// translated op fields must be rebased before origin can leave the key.
pub fn chunk_key(chunk: &SceneChunk, scale_q16: u16, repaint_clip: Option<&ResolvedRect>) -> u64 {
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

/// Whether a command stream replays translated.
///
/// Only streams with no local frames qualify: no clips, transforms, or
/// layers. Their baked device geometry (scissors, glyph phases) moves with
/// content in ways a pure translation cannot reproduce. Everything else —
/// inherited clips (viewport-anchored, static across scrolls), offsets,
/// opacity, draws — is translation-invariant: inherited clips bound the
/// replay to the same viewport, offsets are origin-relative structure, and
/// opacity rides the verts unchanged.
pub fn rebaseable_stream(commands: &[SceneCommand]) -> bool {
    commands.iter().all(|c| {
        !matches!(
            c,
            SceneCommand::PushClip { .. }
                | SceneCommand::PushTransform(_)
                | SceneCommand::BeginLayer { .. }
        )
    })
}

pub struct CachedChunk {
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
    last_frame: u64,
    /// Logical origin the verts were baked at; replay translates from here.
    origin: Point,
    /// Device scale at bake time; a scale change re-emits (never rebases).
    scale: f32,
    /// Whether the stream replays translated (see [`rebaseable_stream`]).
    rebaseable: bool,
}

impl CachedChunk {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        rects: Vec<RectVertex>,
        glyphs: Vec<GlyphVertex>,
        images: Vec<ImageVertex>,
        image_binds: Vec<Arc<ImageGpu>>,
        ops: Vec<Op>,
        atlas_gen: u64,
        origin: Point,
        scale: f32,
        rebaseable: bool,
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
            last_frame: 0,
            origin,
            scale,
            rebaseable,
        }
    }

    /// Device-space translation from the baked origin to `live`, or `None`
    /// when replay must fall back to fresh emission.
    pub fn rebase_for(&self, live: Point, scale: f32) -> Option<(f32, f32)> {
        if !self.rebaseable || self.scale != scale {
            return None;
        }
        let dx = (live.x - self.origin.x) * scale;
        let dy = (live.y - self.origin.y) * scale;
        if dx == 0.0 && dy == 0.0 {
            return Some((0.0, 0.0));
        }
        if self.has_glyphs && dx.fract() != 0.0 {
            return None;
        }
        Some((dx, dy))
    }

    /// Appends translated copies of the cached verts. Scissors and UVs replay
    /// untouched: scissors are inherited (viewport-anchored, static) whenever
    /// `rebaseable` holds, and UV validity is enforced by `rebase_for`.
    pub fn append_rebased(
        &self,
        dx: f32,
        dy: f32,
        rects: &mut Vec<RectVertex>,
        glyphs: &mut Vec<GlyphVertex>,
        images: &mut Vec<ImageVertex>,
    ) {
        rects.extend(self.rects.iter().map(|v| RectVertex {
            pos: [v.pos[0] + dx, v.pos[1] + dy],
            ..*v
        }));
        glyphs.extend(self.glyphs.iter().map(|v| GlyphVertex {
            pos: [v.pos[0] + dx, v.pos[1] + dy],
            ..*v
        }));
        images.extend(self.images.iter().map(|v| ImageVertex {
            pos: [v.pos[0] + dx, v.pos[1] + dy],
            ..*v
        }));
    }

    fn is_live(&self, atlas_gen: u64) -> bool {
        !self.has_glyphs || self.atlas_gen == atlas_gen
    }
}

/// Content-addressed chunk vertex store.
#[derive(Default)]
pub struct ChunkCache {
    map: FxHashMap<u64, CachedChunk>,
    frame: u64,
    pub hits: u64,
    pub misses: u64,
}

impl ChunkCache {
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    pub fn get(&mut self, key: u64, atlas_gen: u64) -> Option<&CachedChunk> {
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

    pub fn insert(&mut self, key: u64, mut chunk: CachedChunk) {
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
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Drops all glyph-bearing entries (e.g. after an atlas repack —
    /// normally handled lazily via `is_live`, this is the eager path).
    pub fn clear_glyphs(&mut self) {
        self.map.retain(|_, c| !c.has_glyphs);
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Rebase a cached op's vertex range onto the live buffer lengths.
    /// Image ops shift by both the vertex base and the bind base (the
    /// live batch's `image_binds` was extended before the ops).
    pub fn rebased(
        op: &Op,
        rect_base: u32,
        glyph_base: u32,
        image_base: u32,
        image_bind_base: u32,
    ) -> Op {
        match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start + rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
            } => Op::Glyphs {
                start: start + glyph_base,
                count,
                scissor,
                linear,
            },
            Op::Images {
                start,
                count,
                scissor,
                bind,
            } => Op::Images {
                start: start + image_base,
                count,
                scissor,
                bind: bind + image_bind_base,
            },
            // Filter layers never replay: BeginLayer makes the stream
            // non-rebaseable (`rebaseable_stream`), so `rebase_for`
            // rejects the chunk and it re-emits fresh. Pass through for
            // exhaustiveness; a stale params index is never read.
            Op::BeginLayer {
                region,
                surface_region,
                paint,
            } => Op::BeginLayer {
                region,
                surface_region,
                paint,
            },
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            } => Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            },
            // Material stamps carry a generated quad (no buffer range) and
            // a self-contained paint bundle: nothing to rebase.
            Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            },
        }
    }

    /// Convert frame-global ranges captured on a cache miss to ranges local
    /// to this cached chunk. `rebased` applies the inverse when replaying.
    pub fn localized(
        op: &Op,
        rect_base: u32,
        glyph_base: u32,
        image_base: u32,
        image_bind_base: u32,
    ) -> Op {
        match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start - rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
            } => Op::Glyphs {
                start: start - glyph_base,
                count,
                scissor,
                linear,
            },
            Op::Images {
                start,
                count,
                scissor,
                bind,
            } => Op::Images {
                start: start - image_base,
                count,
                scissor,
                bind: bind - image_bind_base,
            },
            Op::BeginLayer {
                region,
                surface_region,
                paint,
            } => Op::BeginLayer {
                region,
                surface_region,
                paint,
            },
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            } => Op::EndLayer {
                start: start - rect_base,
                count,
                scissor,
                region,
                surface_region,
                paint,
            },
            Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            },
        }
    }
}
