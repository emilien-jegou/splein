// Single responsibility: The `TextRuntime` service contract — the narrow surface
// the engine core holds from text shaping, plus the process-wide provider slot.
//
// Deliberately narrow: only what `TextLeaf`'s measure/refit/min-content paths,
// the font bootstrap, and the GPU/SHM raster backends actually call. Everything
// about shaping on the concrete provider (Parley stack, glyph caches, font db,
// swash rasterization) stays on the implementing side and never crosses this
// boundary; the engine never learns whose shaper it runs. Every parameter and
// return type is core data.

use crate::foundation::Constraints;
use crate::text::config::{TextConfig, TextShapeParams};
use crate::text::glyph::GlyphKey;
use crate::text::layout::TextLayout;
use crate::text::GlyphBitmap;
use std::sync::Arc;

/// Shaped layout handed to the retained tree, cloned into per-node caches.
pub type ShapedLayout = Arc<TextLayout>;

/// The engine-facing text services contract: shape, probe widths, load fonts,
/// rasterize glyphs for device-pixel engines.
pub trait TextRuntime: Send + Sync {
    /// Shape `config` under `constraints` into a laid-out, shareable run set.
    fn shape_config(&self, config: &TextConfig, constraints: Constraints) -> Arc<TextLayout>;

    /// Register font bytes with the provider's database.
    fn load_font(&self, bytes: &[u8]);

    /// Narrowest wrapped width of `config` (longest word), unbounded offer.
    ///
    /// Default: shape once, read back — providers may specialize for speed.
    fn min_inline_width(&self, config: &TextConfig) -> f32 {
        self.shape_config(config, Constraints::UNCONSTRAINED).total_size.width
    }

    /// Widest single-line width of `config`, unbounded offer.
    ///
    /// Default mirrors [`TextRuntime::min_inline_width`].
    fn max_inline_width(&self, config: &TextConfig) -> f32 {
        self.shape_config(config, Constraints::UNCONSTRAINED).total_size.width
    }

    /// Rasterize a glyph at a quarter-pixel subpixel position, handing the
    /// consumer the bitmap (a borrow of the provider's cache) or `None` on a
    /// degenerate glyph. Object-safe form: the consumer keeps results in its
    /// own captured state.
    fn raster_glyph_exact(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        f: &mut dyn FnMut(Option<GlyphBitmap<'_>>),
    );

    /// Scaled sibling for device-pixel engines: the outline rasterizes at
    /// `size * quantize_raster_scale(scale)`; near-unity scales delegate to
    /// [`Self::raster_glyph_exact`] exactly (shared slot, shared bitmap).
    fn raster_glyph_exact_scaled(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        scale: f32,
        f: &mut dyn FnMut(Option<GlyphBitmap<'_>>),
    );
}

/// The lower-level `shape(params) -> owned layout` entry, kept for providers
/// that build from raw [`TextShapeParams`].
pub trait TextShaper {
    /// Shapes a text string into multi-line glyph layouts.
    fn shape(&self, params: TextShapeParams) -> TextLayout;
}
