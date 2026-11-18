// Single responsibility: The `TextRuntime` service contract — the narrow surface
// the engine core holds from text shaping — plus the process-wide provider slot.
//
// Deliberately narrow: only what `TextLeaf`'s measure/refit/min-content paths and
// the font bootstrap actually call. Everything about shaping on the concrete
// provider (Parley stack, glyph caches, font db) stays on the implementing side
// and never crosses this boundary; the engine never learns whose shaper it runs.

use crate::foundation::Constraints;
use crate::text::config::{TextConfig, TextShapeParams};
use crate::text::layout::TextLayout;
use std::sync::Arc;

/// Shaped layout handed to the retained tree, cloned into per-node caches.
pub type ShapedLayout = Arc<TextLayout>;

/// The engine-facing text services contract: shape, probe widths, load fonts.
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
}

/// The lower-level `shape(params) -> owned layout` entry, kept for providers
/// that build from raw [`TextShapeParams`].
pub trait TextShaper {
    /// Shapes a text string into multi-line glyph layouts.
    fn shape(&self, params: TextShapeParams) -> TextLayout;
}
