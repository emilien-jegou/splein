// Single responsibility: the glyph rasterizer stack — analytic exact
// coverage, the bitmap cache, and the swash-backed entry points. Pure
// pixel production from `GlyphRun` data; the shaping stack lives upstream
// in `riode-elements`.
mod imports {
    pub(super) use crate::counts;
    pub(super) use crate::texel::{self, Rounding};
}

pub(crate) mod analytic;
pub(crate) mod atlas;
pub(crate) mod glyph_cache;
pub(crate) mod raster;

pub(crate) use raster::{quantize_raster_scale, quantize_y, GlyphBitmap};
