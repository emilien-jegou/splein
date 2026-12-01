// In crates/riode/src/text/layout.rs:
// Replace TextLayout implementation:

use crate::text::glyph::ShapedLine;
use riode_core::foundation::IntrinsicSize;
use riode_core::scene::glyph::GlyphRun;
use std::ops::Deref;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    pub lines: Vec<ShapedLine>,
    pub total_size: IntrinsicSize,
    /// The render-side glyph run, built ONCE at shape time and shared
    /// verbatim every paint. Allocation identity is load-bearing: scene
    /// hashing and the engines' motion inference key on the `Arc` pointer.
    pub run: Arc<GlyphRun>,
    /// One glyph run per distinct foreground colour, in first-appearance
    /// order — empty when the whole run shares the base colour. A styled
    /// paragraph paints one command per entry (T5.3); a plain one reads
    /// `run` alone.
    pub runs_by_color: Vec<(riode_core::foundation::Color, Arc<GlyphRun>)>,
}

impl TextLayout {
    pub fn new(lines: Vec<ShapedLine>, total_size: IntrinsicSize) -> Self {
        Self {
            lines,
            total_size,
            run: Arc::new(GlyphRun::default()),
            runs_by_color: Vec::new(),
        }
    }

    /// A layout that carries its projected [`GlyphRun`] (shape-time path).
    pub fn with_run(lines: Vec<ShapedLine>, total_size: IntrinsicSize, run: Arc<GlyphRun>) -> Self {
        Self {
            lines,
            total_size,
            run,
            runs_by_color: Vec::new(),
        }
    }

    /// Attaches the per-colour glyph runs (T5.3).
    pub fn with_runs_by_color(
        mut self,
        runs_by_color: Vec<(riode_core::foundation::Color, Arc<GlyphRun>)>,
    ) -> Self {
        self.runs_by_color = runs_by_color;
        self
    }
}

impl Deref for TextLayout {
    type Target = [ShapedLine];
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        &self.lines
    }
}
