// Responsibility: The tile canvas example row and its cell — a two-axis grid whose coordinates go
// negative, over the `TileCanvas` component.

use riode::prelude::*;
use riode_primitives::props::fill;

use super::chrome::*;
use super::windowed::*;

pub const TILE_SIZE: f32 = 48.0;
pub const TILE_ROWS: usize = 64;
pub const TILE_COLS: usize = 64;
/// Tiles of dead space above and left of the canvas's coordinate 0 — what makes the negative half
/// reachable, since `Span` has no negative index.
pub const TILE_PAD_TILES: i64 = 2;
/// The same dead space in pixels, for the box the viewport measures.
pub const TILE_PAD_PX: f32 = TILE_SIZE * 2.0;

/// A tile canvas opened above and left of its own origin: coordinate 0 sits two tiles in from the
/// corner, so the first cell on screen is `(-2,-2)` and panning a hundred pixels crosses zero.
#[component]
pub fn TileCanvasRow(label: &'static str, handle: ScrollHandle) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label=label />
            </row>
            <g w="fill" h="fill" clip cursor="grab">
                <ScrollView
                    width="fill"
                    height="fill"
                    axis=ScrollAxes::BOTH
                    handle=handle
                    thumb_fill={thumb_ink()}
                >
                    <TileCanvas
                        rows=TILE_ROWS
                        cols=TILE_COLS
                        tile=TILE_SIZE
                        pad=TILE_PAD_PX
                        cell={|row, col| view! { <TileCell row=row col=col /> }}
                    />
                </ScrollView>
            </g>
        </row>
    }
}

/// One canvas tile: it is handed a window index and draws the coordinate that index names.
#[component]
pub fn TileCell(row: usize, col: usize) -> impl IntoElement {
    let y = i64::try_from(row).unwrap_or(i64::MAX) - TILE_PAD_TILES;
    let x = i64::try_from(col).unwrap_or(i64::MAX) - TILE_PAD_TILES;
    let checker = if (row + col).is_multiple_of(2) {
        0xEDEFF3
    } else {
        0xE2E5EC
    };
    // The two axes through the origin are tinted, so a pan across the seam has something to read.
    let bg = if x == 0 || y == 0 { 0xD8E0EF } else { checker };
    view! {
        <col w="fill" h="fill" fill=bg place="center">
            <text fs=11 color=INK>{format!("{x},{y}")}</text>
        </col>
    }
}
