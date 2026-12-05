// Responsibility: The tile-to-chunk spatial index — buckets built per frame from the
// surviving chunks, queried with a damage mask.

use super::super::foundation::ResolvedRect;
use super::tiles::{Tile, TileMask, MAX_TILES_PER_CHUNK};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

/// Spatial index from screen tiles to chunk indices.
///
/// Built once per frame from the chunks that survive viewport culling, then
/// queried with a [`TileMask`]. Chunks spanning too many tiles are held in
/// `large` and probed directly, keeping the bucket map proportional to content
/// area rather than to a background chunk's window coverage.
#[derive(Clone, Debug, Default)]
pub struct TileChunkIndex {
    /// Every chunk in the index, for the "all tiles" mask: a damage rect too large
    /// to enumerate must still repaint everything, not nothing.
    all: Vec<u32>,
    tiles: FxHashMap<Tile, SmallVec<[u32; 4]>>,
    large: SmallVec<[u32; 8]>,
    chunk_count: usize,
}

impl TileChunkIndex {
    #[must_use]
    pub fn build(chunks: impl IntoIterator<Item = (u32, ResolvedRect)>) -> Self {
        let mut index = Self::default();
        for (chunk, bounds) in chunks {
            index.chunk_count += 1;
            index.all.push(chunk);
            let Some(span) = Tile::span(bounds) else {
                continue;
            };
            if span.tiles() > MAX_TILES_PER_CHUNK {
                index.large.push(chunk);
                continue;
            }
            for tile in span.iter() {
                index.tiles.entry(tile).or_default().push(chunk);
            }
        }
        index
    }

    #[must_use]
    pub fn chunk_count(&self) -> usize {
        self.chunk_count
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chunk_count == 0
    }

    /// Appends candidate chunk indices whose tiles intersect the mask. Results
    /// are conservative and may contain duplicates; callers should probe each
    /// candidate precisely (and mark visited chunks).
    #[cfg(test)]
    pub(super) fn large_for_tests(&self) -> &[u32] {
        &self.large
    }

    pub fn query_into(&self, mask: &TileMask, out: &mut Vec<u32>) {
        if mask.overflow() {
            // An unenumerable damage rect covers everything: every chunk is a
            // candidate, which is what the mask means (see `TileMask::overflow`).
            out.extend(self.all.iter().copied());
            return;
        }
        out.extend(self.large.iter().copied());
        for tile in mask.iter() {
            if let Some(bucket) = self.tiles.get(tile) {
                out.extend(bucket.iter().copied());
            }
        }
    }

    #[must_use]
    pub fn query(&self, mask: &TileMask) -> Vec<u32> {
        let mut out = Vec::new();
        self.query_into(mask, &mut out);
        out
    }
}
