// Single responsibility: the glyph rasterizer stack — analytic exact
// coverage, the bitmap cache, and the swash-backed entry points. Pure
// pixel production from `GlyphRun` data; the shaping stack lives upstream
// in `riode-elements`.
pub mod analytic;
pub mod atlas;
pub mod glyph_cache;
pub mod raster;

pub use raster::{
    quantize_raster_scale, quantize_y, raster_size_bits, GlyphBitmap, GlyphKey,
    GlyphRasterizer, SMALL_TEXT_HINT_CUTOFF_PX, STEM_DARKENING_MAX_PX,
};
