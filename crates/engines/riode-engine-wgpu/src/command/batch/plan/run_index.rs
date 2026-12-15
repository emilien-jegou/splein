// Responsibility: The tile index that answers "does this draw intersect the run so far" sub-quadratically.
//
// A run is a sequence of draws whose bounds are pairwise disjoint — that is the *invariant* the
// planner proves before it reorders them. Proving it by testing the newcomer against every member is
// O(k) per draw and therefore O(n²) for a scene of n small disjoint boxes (a virtualized list, a
// canvas of cards), which is exactly the scene shape the reorder exists to serve.
//
// This index narrows the candidates to the draws that share a tile with the newcomer. It is exact
// where it matters — the caller still runs `intersects` on each candidate — so a false candidate
// costs a comparison and a missed candidate is impossible: a draw covers every tile its bounds touch,
// and a newcomer is compared against every draw registered in a tile it touches itself.
//
// Three guards keep the structure honest rather than clever:
//
// - a draw covering more than `BIG_CELLS` cells is filed in a short "big" list that is always
//   checked; a full-window backdrop must not pay for thousands of cells nor force a scan;
// - a total cell budget bounds the memory a pathological run can claim, and past it the index
//   answers "maybe" for everything (the caller then does what it did before: flush the run). The
//   order proof stays conservative, never wrong;
// - degenerate bounds (empty or non-finite) are filed as big, so a NaN cannot silently escape a
//   comparison it would have been part of.

use rustc_hash::FxHashMap;

use super::*;

/// Device pixels per tile edge. Not a micro-optimisation: a UI draw is usually tens of pixels, so a
/// 32-pixel cell holds the few draws near it and keeps the candidate set flat as a run grows.
const TILE: f32 = 32.0;

/// A draw covering more cells than this is filed as "big" rather than tiled. Backdrops and effect
/// fields are the shapes that hit it, and they are few.
const BIG_CELLS: usize = 256;

/// Total tiles one run may claim before the index gives up and answers "maybe" forever.
const CELL_BUDGET: usize = 16_384;

/// How many draws a run holds before the index starts tiling.
///
/// Below this the comparison is the cheaper answer, and the run is where almost every draw lands: a
/// page of boxes that each clip is a hundred runs of one or two members, so tiling them was paying a
/// cell computation and two hash inserts per draw to narrow a candidate set of two. The tiled path
/// still exists for the shape it was built for — a long run of small disjoint boxes.
const LINEAR_RUN: usize = 8;

/// Which draws a run already holds, indexed by the tiles their padded bounds cover.
pub(crate) struct RunIndex {
    tiles: FxHashMap<(i32, i32), Vec<u32>>,
    /// Bounds of every registered draw, by index: the exact test after a candidate is found.
    bounds: Vec<ResolvedRect>,
    /// Draws too large to tile, checked on every query. Short by construction.
    big: Vec<u32>,
    /// Budget spent: past it, every query is a maybe.
    exhausted: bool,
    /// Whether the members are filed in tiles yet. False while the run is short enough that a scan of
    /// `bounds` is the cheaper proof.
    tiled: bool,
    /// How many exact bounds comparisons this index has asked for. Test instrumentation only, so it
    /// costs nothing in a release build while letting a probe assert the cost shape.
    #[cfg(test)]
    pub(crate) probes: std::cell::Cell<u64>,
}

impl RunIndex {
    pub(crate) fn new() -> Self {
        RunIndex {
            tiles: FxHashMap::default(),
            bounds: Vec::new(),
            big: Vec::new(),
            exhausted: false,
            tiled: false,
            #[cfg(test)]
            probes: std::cell::Cell::new(0),
        }
    }

    /// Whether any draw registered so far intersects `bounds`. Conservative in exactly one
    /// direction: `true` may be an over-approximation (an exhausted index says so), `false` is a
    /// proof that nothing registered overlaps.
    pub(crate) fn overlaps(&mut self, bounds: ResolvedRect) -> bool {
        if self.exhausted {
            return true;
        }
        if !self.tiled {
            // Exact, and cheaper than two hash lookups for a run this short: no tile can narrow a
            // candidate set that is already the whole run.
            return self.bounds.iter().any(|held| {
                self.count();
                held.intersects(&bounds)
            });
        }
        for index in &self.big {
            self.count();
            if self.bounds[*index as usize].intersects(&bounds) {
                return true;
            }
        }
        let Some(range) = cells_of(bounds) else {
            // A draw whose own bounds cannot be tiled cannot be compared faithfully either: ask the
            // caller to flush rather than answer from a partial view.
            return true;
        };
        for ty in range.min_y..=range.max_y {
            for tx in range.min_x..=range.max_x {
                let Some(bucket) = self.tiles.get(&(tx, ty)) else {
                    continue;
                };
                for index in bucket {
                    self.count();
                    if self.bounds[*index as usize].intersects(&bounds) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Files one draw. Call only after [`RunIndex::overlaps`] answered `false` for the same bounds.
    pub(crate) fn insert(&mut self, bounds: ResolvedRect) {
        let index = counts::fitted(self.bounds.len());
        self.bounds.push(bounds);
        if !self.tiled {
            if self.bounds.len() <= LINEAR_RUN {
                return;
            }
            // The run just became one the scan is wrong for. File what it already holds, and from here
            // on every draw goes straight into a tile.
            self.tiled = true;
            for member in 0..self.bounds.len() {
                self.file(counts::fitted(member));
            }
            return;
        }
        self.file(index);
    }

    /// Files one draw's bounds in the tiles they cover, or in the short list of draws too big to tile.
    fn file(&mut self, index: u32) {
        let bounds = self.bounds[index as usize];
        let Some(range) = cells_of(bounds) else {
            self.big.push(index);
            return;
        };
        let cells = range.cell_count();
        if cells > BIG_CELLS {
            self.big.push(index);
            return;
        }
        if self.tiles.len() + cells > CELL_BUDGET {
            // Over budget: stop indexing and let the next query flush the run. Handing back "maybe"
            // is the same shape as the overlap barrier the caller already has, so correctness does
            // not depend on the index being exhaustive.
            self.exhausted = true;
            return;
        }
        for ty in range.min_y..=range.max_y {
            for tx in range.min_x..=range.max_x {
                self.tiles.entry((tx, ty)).or_default().push(index);
            }
        }
    }

    /// Forgets the run. The caller has flushed it, so nothing in here describes the live run.
    pub(crate) fn clear(&mut self) {
        self.tiles.clear();
        self.bounds.clear();
        self.big.clear();
        self.exhausted = false;
        self.tiled = false;
    }

    fn count(&self) {
        #[cfg(test)]
        self.probes.set(self.probes.get() + 1);
    }
}

/// The tile range a padded rect covers, or `None` when the rect cannot be tiled at all (empty or
/// non-finite) and its owner has to be filed as big.
struct CellRange {
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
}

impl CellRange {
    fn cell_count(&self) -> usize {
        let width = (self.max_x - self.min_x + 1) as i64;
        let height = (self.max_y - self.min_y + 1) as i64;
        usize::try_from(width * height).unwrap_or(usize::MAX)
    }
}

fn cells_of(bounds: ResolvedRect) -> Option<CellRange> {
    if !bounds.is_finite() {
        return None;
    }
    // Empty draws (a point-like glyph run, a collapsed box) still occupy their origin: a run
    // invariant that dropped them would let two of them reorder against each other.
    let (x0, y0) = (bounds.x, bounds.y);
    let (x1, y1) = (bounds.right().max(bounds.x), bounds.bottom().max(bounds.y));
    // Clamped rather than rejected: a coordinate beyond any real framebuffer is still a coordinate,
    // and refusing it would only cost the index its narrowing.
    let to_cell = |value: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "clamped to ±1e7 one line up, which an i32 holds with room, so the cast is a floor"
        )]
        let cell = (value / TILE).floor().clamp(-1.0e7, 1.0e7) as i32;
        cell
    };
    let range = CellRange {
        min_x: to_cell(x0),
        min_y: to_cell(y0),
        max_x: to_cell(x1),
        max_y: to_cell(y1),
    };
    // A single cell is one comparison even at a huge coordinate, but a rect so large that its cell
    // span overflows the counter is not tileable in any useful sense.
    (range.max_x >= range.min_x && range.max_y >= range.min_y).then_some(range)
}

#[cfg(test)]
#[path = "run_index_tests.rs"]
mod tests;
