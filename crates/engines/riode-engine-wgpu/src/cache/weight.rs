// Responsibility: What a retained chunk weighs, and the budget that bounds the total.

use super::*;

use std::mem::size_of;

/// Bytes of retained chunk geometry the cache may hold, and the floor below which it stops counting.
///
/// The cap used to be a count (512 entries), which is the wrong unit for what runs out: one entry is
/// a viewport of glyphs and another is a two-card box, and a count charges them the same. Measured on
/// this tree, a chunk of 480 glyphs retains 2 880 glyph vertices (92 KB) against a few hundred bytes
/// for a small card, so 512 entries is anywhere from a fraction of a megabyte to 50 MB depending on
/// the scene (`tests/workload/report.rs` prints the retained total).
///
/// Why bytes and not a count *as well*: the device runs out of memory, not of entries. The floor
/// exists for the one case bytes cannot serve — a single chunk larger than the whole budget, which
/// must still be cacheable or a big scene would re-lower itself every frame — so the cache keeps at
/// least one entry whatever its size.
pub(crate) const MAX_CHUNK_BYTES: usize = 16 << 20;
/// The cache always keeps one entry, however large: a budget that evicts the only chunk in a
/// one-chunk scene turns every frame into a re-lower.
pub(crate) const MIN_CHUNKS: usize = 1;

impl CachedChunk {
    /// What this entry costs to retain, in bytes: its geometry, its ops and the vertex counts it
    /// carries.
    ///
    /// Stack bytes, not heap: an `Op` holds `LayerPaint` clones whose pass lists are `Arc`s shared
    /// with the scene, and a `GlyphRun` is shared the same way, so counting them here would charge
    /// one program to every chunk that names it. What the cache uniquely owns is the vertex arrays
    /// and the op vector, which is exactly what a replay re-emits (R23).
    pub(crate) fn retained_bytes(&self) -> usize {
        let verts = size_of::<RectVertex>() * (self.rects.len() + self.paths.len())
            + size_of::<GlyphVertex>() * self.glyphs.len()
            + size_of::<ImageVertex>() * self.images.len();
        let ops = size_of::<Op>() * self.ops.len();
        // The atlas slots and image binds are references into pools that own the real memory; the
        // vectors that hold them are this entry's.
        let refs = (size_of::<AtlasSlot>() * self.atlas_slots.len())
            + size_of::<Arc<ImageGpu>>() * self.image_binds.len();
        verts + ops + refs
    }
}
