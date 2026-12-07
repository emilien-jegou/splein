// Responsibility: Screen-tile damage masks — the tile set, spans, and per-element mask.

use rustc_hash::FxHashSet;

use super::super::foundation::narrow::{self, Rounding};
use super::super::foundation::ResolvedRect;

/// Edge length of a damage/index tile in logical pixels.
pub const TILE_SIZE: f32 = 64.0;

/// Chunks covering more than this many tiles are kept in an "always probe" list
/// instead of being inserted into every tile bucket. Background chunks often
/// span the whole window; enumerating their tiles would dominate index build
/// cost for no query benefit.
pub(super) const MAX_TILES_PER_CHUNK: u32 = 32;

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
        let far_x = rect.x + rect.width;
        let far_y = rect.y + rect.height;
        if !rect.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
            || !far_x.is_finite()
            || !far_y.is_finite()
        {
            return None;
        }
        let x0 = narrow::signed(rect.x / TILE_SIZE, Rounding::Floor);
        let y0 = narrow::signed(rect.y / TILE_SIZE, Rounding::Floor);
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
        // Signed on purpose (a reversed span is empty), and the `max(0)` is what
        // makes the sign drop safe — `cast_unsigned` says so explicitly.
        let width = (i64::from(self.x1) - i64::from(self.x0) + 1).max(0).cast_unsigned();
        let height = (i64::from(self.y1) - i64::from(self.y0) + 1).max(0).cast_unsigned();
        u32::try_from(width.saturating_mul(height)).unwrap_or(u32::MAX)
    }

    pub fn iter(self) -> impl Iterator<Item = Tile> {
        (self.y0..=self.y1).flat_map(move |y| (self.x0..=self.x1).map(move |x| Tile { x, y }))
    }
}

/// Last tile touched by a rectangle whose far edge is `edge`. A far edge that
/// lands exactly on a tile boundary belongs to the preceding tile.
fn last_tile(edge: f32) -> i32 {
    narrow::signed(edge / TILE_SIZE, Rounding::Ceil).saturating_sub(1)
}

/// Above this many tiles, one rectangle is treated as "everything" rather than
/// enumerated.
///
/// A window repaint is at most a few thousand tiles (a 4K window is ~2000), so a
/// rect past this is not a window-sized damage region: it is a scroll content of
/// 200 000 px, or an element with `width = 1e6`. Enumerating it was ~2.4·10⁸ tile
/// inserts in one frame — a freeze with no diagnostic, the exact failure
/// [`MAX_TILES_PER_CHUNK`] already avoids on the index side.
pub const MAX_SPAN_TILES: u32 = 4096;

/// Sparse set of damaged screen tiles.
#[derive(Clone, Debug, Default)]
pub struct TileMask {
    tiles: FxHashSet<Tile>,
    /// Set when one rect was too large to enumerate; means "all tiles".
    overflow: bool,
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
        if span.tiles() > MAX_SPAN_TILES {
            self.overflow = true;
            return;
        }
        self.tiles.extend(span.iter());
    }

    /// Whether a rectangle was too large to enumerate.
    ///
    /// An overflowing mask means every tile: [`Self::contains`] answers `true`
    /// unconditionally, and a consumer that enumerates [`Self::iter`] must check
    /// this flag — enumerating the tiles is what the flag exists to avoid.
    #[must_use]
    pub fn overflow(&self) -> bool {
        self.overflow
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && !self.overflow
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    #[must_use]
    pub fn contains(&self, tile: Tile) -> bool {
        self.overflow || self.tiles.contains(&tile)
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

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
