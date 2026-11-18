// Single responsibility: The `TextShaper` trait contract for multi-line text shaping.

use crate::text::config::TextShapeParams;
use crate::text::layout::TextLayout;

/// Trait contract for shaping strings into multi-line glyph layouts.
pub trait TextShaper {
    /// Shapes a text string into multi-line glyph runs.
    fn shape(&self, params: TextShapeParams) -> TextLayout;
}
