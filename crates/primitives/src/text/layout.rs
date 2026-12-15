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

    /// Expands a selection to visual-line boundaries in this layout.
    pub fn line_span(&self, content: &str, anchor: usize, focus: usize) -> (usize, usize) {
        super::selection::line_span(self, content, anchor, focus)
    }

    /// Resolves a byte offset to a visual line and x position using its affinity.
    pub fn caret_line_col_at(
        &self,
        content: &str,
        offset: usize,
        affinity: riode_core::input::CaretAffinity,
    ) -> Option<(usize, f32)> {
        super::selection::caret_line_col_at(self, content, offset, affinity)
    }

    /// Resolves a byte offset to a caret rectangle using its affinity.
    pub fn caret_rect_at(
        &self,
        content: &str,
        offset: usize,
        affinity: riode_core::input::CaretAffinity,
    ) -> Option<riode_core::foundation::ResolvedRect> {
        super::selection::caret_rect_at(self, content, offset, affinity)
    }

    /// Finds the content offset at x on a visual line.
    pub fn offset_at_visual_line(&self, content: &str, line_idx: usize, x: f32) -> Option<usize> {
        super::selection::offset_at_visual_line(self, content, line_idx, x)
    }

    /// Returns the per-line rectangles covered by a byte range.
    pub fn range_rects(
        &self,
        content: &str,
        start: usize,
        end: usize,
    ) -> Vec<riode_core::foundation::ResolvedRect> {
        super::selection::range_rects(self, content, start, end)
    }

    /// Builds the selection and span highlight bands for this layout.
    pub fn selection_bands(
        &self,
        content: &str,
        selection: &super::selection::TextSelection,
        spans: &[super::config::TextSpan],
    ) -> Vec<super::selection::SpanBand> {
        super::selection::selection_bands(self, content, selection, spans)
    }
}

impl Deref for TextLayout {
    type Target = [ShapedLine];
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        &self.lines
    }
}
