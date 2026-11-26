// Responsibility: Screen-tile damage masks and the tile-to-chunk spatial index.

use super::super::foundation::ResolvedRect;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

/// Edge length of a damage/index tile in logical pixels.
pub const TILE_SIZE: f32 = 64.0;

/// Chunks covering more than this many tiles are kept in an "always probe" list
/// instead of being inserted into every tile bucket. Background chunks often
/// span the whole window; enumerating their tiles would dominate index build
/// cost for no query benefit.
const MAX_TILES_PER_CHUNK: u32 = 32;

/// Integer tile coordinate in logical screen space.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
}

impl Tile {
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Tiles a rectangle touches, inclusive. `None` for empty rectangles.
    #[must_use]
    pub fn span(rect: ResolvedRect) -> Option<TileSpan> {
        if rect.is_empty() {
            return None;
        }
        let x0 = (rect.x / TILE_SIZE).floor() as i32;
        let y0 = (rect.y / TILE_SIZE).floor() as i32;
        let x1 = last_tile(rect.x + rect.width);
        let y1 = last_tile(rect.y + rect.height);
        Some(TileSpan {
            x0,
            y0,
            x1: x1.max(x0),
            y1: y1.max(y0),
        })
    }
}

/// Inclusive tile rectangle.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TileSpan {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl TileSpan {
    #[must_use]
    pub fn tiles(self) -> u32 {
        let width = (self.x1 - self.x0 + 1).max(0) as u32;
        let height = (self.y1 - self.y0 + 1).max(0) as u32;
        width.saturating_mul(height)
    }

    pub fn iter(self) -> impl Iterator<Item = Tile> {
        (self.y0..=self.y1).flat_map(move |y| (self.x0..=self.x1).map(move |x| Tile { x, y }))
    }
}

/// Last tile touched by a rectangle whose far edge is `edge`. A far edge that
/// lands exactly on a tile boundary belongs to the preceding tile.
fn last_tile(edge: f32) -> i32 {
    (edge / TILE_SIZE).ceil() as i32 - 1
}

/// Sparse set of damaged screen tiles.
#[derive(Clone, Debug, Default)]
pub struct TileMask {
    tiles: FxHashSet<Tile>,
}

impl TileMask {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn from_rects(rects: impl IntoIterator<Item = ResolvedRect>) -> Self {
        let mut mask = Self::new();
        for rect in rects {
            mask.insert(rect);
        }
        mask
    }

    /// Marks every tile the rectangle touches.
    pub fn insert(&mut self, rect: ResolvedRect) {
        let Some(span) = Tile::span(rect) else {
            return;
        };
        self.tiles.extend(span.iter());
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    #[must_use]
    pub fn contains(&self, tile: Tile) -> bool {
        self.tiles.contains(&tile)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tile> {
        self.tiles.iter()
    }

    /// Conservative test: any tile the rectangle touches is marked.
    #[must_use]
    pub fn intersects(&self, rect: ResolvedRect) -> bool {
        let Some(span) = Tile::span(rect) else {
            return false;
        };
        span.iter().any(|tile| self.tiles.contains(&tile))
    }
}

/// Spatial index from screen tiles to chunk indices.
///
/// Built once per frame from the chunks that survive viewport culling, then
/// queried with a [`TileMask`]. Chunks spanning too many tiles are held in
/// `large` and probed directly, keeping the bucket map proportional to content
/// area rather than to a background chunk's window coverage.
#[derive(Clone, Debug, Default)]
pub struct TileChunkIndex {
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
    pub fn query_into(&self, mask: &TileMask, out: &mut Vec<u32>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::new(x, y, w, h)
    }

    #[test]
    fn aligned_edges_do_not_spill_into_the_next_tile() {
        let mut mask = TileMask::new();
        mask.insert(rect(0.0, 0.0, TILE_SIZE, TILE_SIZE));
        assert!(mask.contains(Tile::new(0, 0)));
        assert!(!mask.contains(Tile::new(1, 0)));
        assert!(!mask.contains(Tile::new(0, 1)));
        assert!(mask.intersects(rect(63.0, 63.0, 2.0, 2.0)));
        assert!(!mask.intersects(rect(64.0, 0.0, 10.0, 10.0)));
    }

    #[test]
    fn rects_crossing_tiles_mark_every_tile() {
        let mut mask = TileMask::new();
        mask.insert(rect(60.0, 60.0, 8.0, 8.0));
        assert_eq!(mask.len(), 4);
        for tile in [
            Tile::new(0, 0),
            Tile::new(1, 0),
            Tile::new(0, 1),
            Tile::new(1, 1),
        ] {
            assert!(mask.contains(tile), "missing {tile:?}");
        }
    }

    #[test]
    fn index_queries_only_overlapping_chunks() {
        let chunks = [
            (0u32, rect(0.0, 0.0, 32.0, 32.0)),
            (1, rect(200.0, 0.0, 32.0, 32.0)),
            (2, rect(0.0, 400.0, 32.0, 32.0)),
        ];
        let index = TileChunkIndex::build(chunks);
        let mask = TileMask::from_rects([rect(0.0, 0.0, 16.0, 16.0)]);
        let mut candidates = index.query(&mask);
        candidates.sort_unstable();
        candidates.dedup();
        assert_eq!(candidates, vec![0]);
    }

    #[test]
    fn large_chunk_stays_a_candidate() {
        let chunks = [
            (0u32, rect(0.0, 0.0, TILE_SIZE * 8.0, TILE_SIZE * 8.0)),
            (1, rect(0.0, 0.0, 16.0, 16.0)),
        ];
        let index = TileChunkIndex::build(chunks);
        assert_eq!(index.large.as_slice(), &[0]);
        let mask = TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]);
        let candidates = index.query(&mask);
        assert!(candidates.contains(&0));
        assert!(candidates.contains(&1));
    }

    #[test]
    fn tile_selection_matches_brute_force_with_precise_probe() {
        let chunks: Vec<(u32, ResolvedRect)> = (0..64)
            .map(|i| {
                let x = (i % 8) as f32 * 47.0 - 30.0;
                let y = (i / 8) as f32 * 61.0 - 20.0;
                let w = 12.0 + (i % 5) as f32 * 17.0;
                let h = 9.0 + (i % 7) as f32 * 13.0;
                (i as u32, rect(x, y, w, h))
            })
            .collect();
        let damage: Vec<ResolvedRect> = [
            rect(3.0, 5.0, 90.0, 70.0),
            rect(-40.0, 100.0, 50.0, 50.0),
            rect(300.0, 300.0, 20.0, 20.0),
        ]
        .to_vec();
        let index = TileChunkIndex::build(chunks.iter().copied());
        let mask = TileMask::from_rects(damage.iter().copied());
        let mut candidates = index.query(&mask);
        candidates.sort_unstable();
        candidates.dedup();

        let mut expected: Vec<u32> = chunks
            .iter()
            .filter(|(_, bounds)| damage.iter().any(|d| bounds.overlaps(d)))
            .map(|(i, _)| *i)
            .collect();
        expected.sort_unstable();

        let actual: Vec<u32> = candidates
            .into_iter()
            .filter(|i| {
                let bounds = chunks[*i as usize].1;
                damage.iter().any(|d| bounds.overlaps(d))
            })
            .collect();
        assert_eq!(actual, expected);
    }
}
