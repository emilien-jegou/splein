// Responsibility: Shelf packing geometry and gutter padding for an atlas page.

use super::AtlasEntry;
use super::super::super::imports::*;

pub(crate) const ATLAS_SIZE: u32 = 2048;
/// Transparent gutter around every cell so linear taps at borders read
/// replicated edge texels instead of neighbor glyphs.
pub(super) const GUTTER: u32 = 2;
/// Entries unused for this many frames are dropped on repack.
pub(super) const STALE_FRAMES: u64 = 120;

/// Pads raw `w × h` texels into a guttered `(w+2G) × (h+2G)` cell, replicating edge texels outward.
///
/// `texel` is the size of one texel in bytes — 1 for coverage, 4 for a colour picture — and the only
/// thing about the packing that differs between the two page kinds. Zero-filled padding is the right
/// gutter for both: zero coverage paints nothing, and zero alpha is transparent.
///
/// The four bytes of a colour texel move together, so the loop walks texels and copies a slice: a
/// per-byte loop over an RGBA buffer would interleave the channels of its neighbours.
pub(super) fn gutter(w: u32, h: u32, data: &[u8], texel: usize) -> Vec<u8> {
    let (cw, ch) = ((w + 2 * GUTTER) as usize, (h + 2 * GUTTER) as usize);
    let mut padded = vec![0u8; cw * ch * texel];
    for row in 0..ch {
        let sy = counts::fitted(row).saturating_sub(GUTTER).min(h.saturating_sub(1));
        for col in 0..cw {
            let sx = counts::fitted(col).saturating_sub(GUTTER).min(w.saturating_sub(1));
            let src = (sy * w + sx) as usize * texel;
            let dst = (row * cw + col) * texel;
            if let Some(source) = data.get(src..src + texel) {
                padded[dst..dst + texel].copy_from_slice(source);
            }
        }
    }
    padded
}

/// Where a cell sits: its page, the top-left corner of its guttered cell, and its bitmap size.
pub(crate) struct CellRect {
    pub page: u16,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The entry for a cell at `rect`, whose bitmap sits at `bearings` under the pen.
pub(super) fn entry_for(rect: CellRect, bearings: (i32, i32)) -> AtlasEntry {
    let CellRect { page, x, y, w, h } = rect;
    let s = ATLAS_SIZE as f32;
    let (ix0, iy0) = (x + GUTTER, y + GUTTER);
    AtlasEntry {
        u0: ix0 as f32 / s,
        v0: iy0 as f32 / s,
        u1: (ix0 + w) as f32 / s,
        v1: (iy0 + h) as f32 / s,
        w,
        h,
        page,
        left: bearings.0,
        top: bearings.1,
    }
}
