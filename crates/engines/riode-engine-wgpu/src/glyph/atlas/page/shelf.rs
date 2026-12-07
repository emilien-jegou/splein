// Responsibility: Shelf packing geometry and gutter padding for an atlas page.

use super::AtlasEntry;
use super::super::super::imports::*;

pub(super) const ATLAS_SIZE: u32 = 2048;
/// Transparent gutter around every cell so linear taps at borders read
/// replicated edge texels instead of neighbor glyphs.
pub(super) const GUTTER: u32 = 2;
/// Entries unused for this many frames are dropped on repack.
pub(super) const STALE_FRAMES: u64 = 120;

/// Pads raw `w × h` coverage into a guttered `(w+2G) × (h+2G)` cell,
/// replicating edge texels outward.
pub(super) fn gutter(w: u32, h: u32, data: &[u8]) -> Vec<u8> {
    let (cw, ch) = ((w + 2 * GUTTER) as usize, (h + 2 * GUTTER) as usize);
    let mut padded = vec![0u8; cw * ch];
    for row in 0..ch {
        let sy = counts::fitted(row).saturating_sub(GUTTER).min(h.saturating_sub(1));
        for col in 0..cw {
            let sx = counts::fitted(col).saturating_sub(GUTTER).min(w.saturating_sub(1));
            let src_idx = (sy * w + sx) as usize;
            let dst_idx = row * cw + col;
            if src_idx < data.len() {
                padded[dst_idx] = data[src_idx];
            }
        }
    }
    padded
}

pub(super) fn entry_for(page: u16, x: u32, y: u32, w: u32, h: u32) -> AtlasEntry {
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
    }
}
