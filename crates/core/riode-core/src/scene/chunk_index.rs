// Responsibility: The tile-to-chunk spatial index — a dense bucket grid over the viewport, built
// per rebuild from the surviving chunks and queried with a damage mask.

use super::super::foundation::ResolvedRect;
use super::tiles::{Tile, TileMask, TileSpan, MAX_TILES_PER_CHUNK};
use smallvec::SmallVec;

/// Spatial index from screen tiles to chunk indices.
///
/// Built from the chunks that survive viewport culling, then queried with a [`TileMask`]. The
/// buckets are a dense grid over the viewport's own tile span rather than a map keyed by tile: a
/// tile is two small integers inside a rectangle the caller already has, and hashing it was the
/// dominant cost of a frame (measured 2026-12-14: the build alone was ~100 µs of a 133 µs
/// `scene_build` on a 25-chunk scene, which is a hash insert per tile per chunk).
///
/// Two lists stay outside the grid, both probed on every query:
/// - `large`: chunks covering more than [`MAX_TILES_PER_CHUNK`] tiles. A background chunk spans the
///   window, and enumerating its tiles would dominate the build for no query benefit.
/// - `outside`: chunks whose tile span is not entirely inside the grid. A chunk that cannot be
///   bucketed is a candidate for every query, which is the conservative answer; dropping it would
///   lose a chunk the mask may well touch.
#[derive(Clone, Debug, Default)]
pub struct TileChunkIndex {
    /// Every chunk in the index, for the "all tiles" mask: a damage rect too large
    /// to enumerate must still repaint everything, not nothing.
    all: Vec<u32>,
    /// The grid's first tile, and how many tiles it spans.
    origin: Tile,
    cols: u32,
    rows: u32,
    buckets: Vec<SmallVec<[u32; 4]>>,
    large: SmallVec<[u32; 8]>,
    outside: SmallVec<[u32; 8]>,
    chunk_count: usize,
    /// What each position was bucketed with, in input order: the tile span it was placed by.
    /// [`Self::update`] compares against this and patches only what moved.
    entries: Vec<(u32, Option<TileSpan>)>,
    /// The viewport the grid was sized to. A different one is a different grid, so everything is
    /// re-bucketed.
    viewport: Option<ResolvedRect>,
}

impl TileChunkIndex {
    /// The index for these chunks, bucketed into a grid covering `viewport`.
    ///
    /// `viewport` is what the grid is sized to. A query mask is expected to be clipped to the same
    /// rectangle (that is what `renderer::scene_build::rasterize` does before asking), so a tile
    /// outside the grid has no chunks in it by construction — and any chunk reaching outside the
    /// grid is in `outside`, and therefore still a candidate.
    #[must_use]
    pub fn build(
        chunks: impl IntoIterator<Item = (u32, ResolvedRect)>,
        viewport: ResolvedRect,
    ) -> Self {
        let mut index = Self {
            viewport: Some(viewport),
            ..Self::default()
        };
        // A degenerate viewport leaves the grid at zero columns: nothing is inside it, every chunk
        // lands in `outside`, and `all` already means "every chunk is a candidate".
        if let Some(grid) = Tile::span(viewport) {
            index.origin = Tile::new(grid.x0, grid.y0);
            index.cols = u32::try_from(i64::from(grid.x1) - i64::from(grid.x0) + 1).unwrap_or(0);
            index.rows = u32::try_from(i64::from(grid.y1) - i64::from(grid.y0) + 1).unwrap_or(0);
            index.buckets = vec![SmallVec::new(); (index.cols * index.rows) as usize];
        }
        for (chunk, bounds) in chunks {
            index.all.push(chunk);
            let span = Tile::span(bounds);
            index.bucket(chunk, span);
            index.entries.push((chunk, span));
        }
        index.chunk_count = index.all.len();
        index
    }

    /// Brings the index up to date with this frame's chunks, patching only what changed.
    ///
    /// An index that is rebuilt whenever *any* chunk moved is an index that is rebuilt on every
    /// frame an element is animating — and that rebuild was the dominant term of an idle frame's
    /// `scene_build` (measured 2026-12-14: a frame with one moving chunk cost 103.9 µs against
    /// 37.8 µs for the same scene standing still). A mover only changes its own tiles, so the frame
    /// compares each position's span with the one it was bucketed under and re-buckets the
    /// difference: O(chunks) comparisons when nothing moved, one chunk's tiles when one did.
    ///
    /// The positions themselves are part of the input: a chunk leaving the scene shifts the ones
    /// after it, and the index stores positions, so a different position list is a fresh build.
    pub fn update(&mut self, chunks: &[(u32, ResolvedRect)], viewport: ResolvedRect) {
        let same_list = self.viewport == Some(viewport)
            && chunks.len() == self.entries.len()
            && chunks
                .iter()
                .zip(&self.entries)
                .all(|((position, _), (was, _))| position == was);
        if !same_list {
            *self = Self::build(chunks.iter().copied(), viewport);
            return;
        }
        for (index, (position, bounds)) in chunks.iter().enumerate() {
            let span = Tile::span(*bounds);
            let previous = self.entries[index].1;
            if previous == span {
                continue;
            }
            self.unbucket(*position, previous);
            self.bucket(*position, span);
            self.entries[index].1 = span;
        }
    }

    /// Adds one chunk to the buckets its span covers.
    ///
    /// A chunk the grid cannot *place* goes in `outside`, exactly like one whose span does not fit
    /// the grid: both mean "no bucket describes me", and the conservative answer to that is to be a
    /// candidate for every query. It used to return early, which put the chunk in no bucket and in
    /// no list — so no query ever answered with it and the renderer never drew it. `Tile::span`
    /// answers `None` for a box that is not a positive finite rectangle, and a chunk bound can be
    /// exactly that: `Clip::to_unbounded_rect` writes an infinity for an axis a clip does not cut,
    /// and a clip that collapses leaves a zero-extent box. Content in the display list, alive in the
    /// tree, and on screen only on a frame that repainted everything is too high a price for a
    /// lookup that costs one more precise probe.
    fn bucket(&mut self, chunk: u32, span: Option<TileSpan>) {
        let Some(span) = span else {
            self.outside.push(chunk);
            return;
        };
        if span.tiles() > MAX_TILES_PER_CHUNK {
            self.large.push(chunk);
            return;
        }
        if !self.covers(span) {
            self.outside.push(chunk);
            return;
        }
        for tile in span.iter() {
            if let Some(at) = self.slot(tile) {
                self.buckets[at].push(chunk);
            }
        }
    }

    /// Takes one chunk back out of the buckets its previous span covered.
    fn unbucket(&mut self, chunk: u32, span: Option<TileSpan>) {
        let Some(span) = span else {
            self.outside.retain(|candidate| *candidate != chunk);
            return;
        };
        if span.tiles() > MAX_TILES_PER_CHUNK {
            self.large.retain(|candidate| *candidate != chunk);
            return;
        }
        if !self.covers(span) {
            self.outside.retain(|candidate| *candidate != chunk);
            return;
        }
        for tile in span.iter() {
            if let Some(at) = self.slot(tile) {
                self.buckets[at].retain(|candidate| *candidate != chunk);
            }
        }
    }

    /// Whether every tile of `span` is inside the grid.
    ///
    /// The grid is a rectangle and the span is a rectangle, so both corners being inside is the
    /// same statement as the whole span being inside.
    fn covers(&self, span: TileSpan) -> bool {
        self.slot(Tile::new(span.x0, span.y0)).is_some()
            && self.slot(Tile::new(span.x1, span.y1)).is_some()
    }

    /// The bucket index of `tile`, or `None` when it lies outside the grid.
    fn slot(&self, tile: Tile) -> Option<usize> {
        let x = u32::try_from(tile.x - self.origin.x).ok()?;
        let y = u32::try_from(tile.y - self.origin.y).ok()?;
        (x < self.cols && y < self.rows).then(|| (y * self.cols + x) as usize)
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
        out.extend(self.outside.iter().copied());
        for tile in mask.iter() {
            if let Some(at) = self.slot(*tile) {
                out.extend(self.buckets[at].iter().copied());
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
