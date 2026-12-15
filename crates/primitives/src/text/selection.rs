// Single responsibility: Readonly text selection model and hit queries.
//
// Covers the mouse-only, opt-in model: byte-offset caret mapping from a shaped
// layout, word expansion for double-click, per-line highlight rectangles, and
// the document-order helpers the router uses to span a range across runs.
// Keyboard and clipboard are deliberately out of scope.

use crate::text::layout::TextLayout;
use riode_core::foundation::{Point, ResolvedRect};
use riode_core::input::CaretAffinity;
use unicode_segmentation::UnicodeSegmentation;

/// Width of the caret drawn for a focused collapsed selection.
///
/// One pixel, like a browser caret: it marks a position rather than looking
/// like an editable field.
pub const CARET_WIDTH: f32 = 1.0;

/// Byte-offset range inside one text node's content.
///
/// `anchor` is the fixed press point, `focus` the moving edge, so direction
/// survives re-expansion during a drag. Both snap to `char` boundaries.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: usize,
    pub focus: usize,
}

impl TextSelection {
    /// Creates a collapsed caret at an offset.
    pub fn collapsed(offset: usize) -> Self {
        Self {
            anchor: offset,
            focus: offset,
        }
    }

    /// Whether the range selects nothing.
    pub fn is_collapsed(self) -> bool {
        self.anchor == self.focus
    }

    /// Ordered `(start, end)` byte offsets.
    pub fn normalized(self) -> (usize, usize) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }
}

/// Click-count granularity latched for the active gesture.
///
/// A double-press drag extends by words, a triple-press by paragraph; the
/// latch is what keeps a word-drag from collapsing back to characters.
/// Lives in `input::selection` (the gesture orchestrator owns the concept);
/// re-exported here for the selection math's callers.
pub use riode_core::input::selection::SelectionGranularity;

/// Whether a character belongs to a double-click word run.
///
/// Letters, digits, and underscore form words; CJK ideographs report as
/// alphanumeric so a CJK run selects as one word for now (UAX #29 segmentation
/// is the follow-up). Whitespace and punctuation break words.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a UAX#29 chunk counts as a word stop for keyboard jumps.
///
/// Only alphanumeric runs (plus underscore) stop the caret; whitespace and
/// punctuation are skipped over, matching Ctrl+Arrow behavior.
fn is_word_chunk(chunk: &str) -> bool {
    chunk
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Snaps a byte offset to a valid `char` boundary, clamping to the content.
pub fn snap_to_boundary(content: &str, offset: usize) -> usize {
    let offset = offset.min(content.len());
    if content.is_char_boundary(offset) {
        return offset;
    }
    // Walk forward to the next boundary; the string end always is one.
    let mut next = offset + 1;
    while next < content.len() && !content.is_char_boundary(next) {
        next += 1;
    }
    next.min(content.len())
}

/// Word (or whitespace/punctuation run) containing `offset`, per UAX #29.
///
/// `"don't"` stays one word and CJK/emoji segment by the standard rules.
/// Double-clicking whitespace selects the whitespace run, punctuation the
/// punctuation run — *something* rather than nothing.
pub fn word_bounds(content: &str, offset: usize) -> (usize, usize) {
    if content.is_empty() {
        return (0, 0);
    }
    let offset = snap_to_boundary(content, offset);
    let mut last = (0, 0);
    for (start, chunk) in content.split_word_bound_indices() {
        let end = start + chunk.len();
        last = (start, end);
        if offset >= start && offset < end {
            return (start, end);
        }
    }
    // A caret at the very end belongs to the final chunk.
    last
}

/// Byte offset of every grapheme boundary, ending with the content length.
pub fn grapheme_boundaries(content: &str) -> Vec<usize> {
    let mut out: Vec<usize> = content.grapheme_indices(true).map(|(i, _)| i).collect();
    out.push(content.len());
    out
}

/// Steps one grapheme cluster left (`dir < 0`) or right.
///
/// From inside a cluster the caret first snaps to that cluster's edge, so
/// emoji ZWJ sequences and combining marks are never split.
pub fn move_grapheme(content: &str, offset: usize, dir: i8) -> usize {
    let offset = snap_to_boundary(content, offset);
    let bounds = grapheme_boundaries(content);
    if dir < 0 {
        bounds
            .iter()
            .rev()
            .find(|&&b| b < offset)
            .copied()
            .unwrap_or(0)
    } else {
        bounds
            .iter()
            .find(|&&b| b > offset)
            .copied()
            .unwrap_or(content.len())
    }
}

/// Jumps to the next word edge left (`dir < 0`) or right, for Ctrl+Arrow.
///
/// From inside a word the caret stops at that word's edge; otherwise it skips
/// whitespace and punctuation to the neighbouring word. Falls back to the
/// content ends when no word lies in that direction.
pub fn word_edge(content: &str, offset: usize, dir: i8) -> usize {
    let offset = snap_to_boundary(content, offset);
    let chunks: Vec<(usize, usize, bool)> = content
        .split_word_bound_indices()
        .map(|(s, chunk)| (s, s + chunk.len(), is_word_chunk(chunk)))
        .collect();
    if dir < 0 {
        word_edge_left(&chunks, offset)
    } else {
        word_edge_right(&chunks, offset, content.len())
    }
}

fn word_edge_left(chunks: &[(usize, usize, bool)], offset: usize) -> usize {
    let mut previous_start = 0;
    for &(start, end, is_word) in chunks {
        if !is_word {
            continue;
        }
        if offset > start && offset <= end {
            return start;
        }
        if start >= offset {
            return previous_start;
        }
        previous_start = start;
    }
    previous_start
}

fn word_edge_right(chunks: &[(usize, usize, bool)], offset: usize, content_len: usize) -> usize {
    let mut next_end = content_len;
    for &(start, end, is_word) in chunks.iter().rev() {
        if !is_word {
            continue;
        }
        if offset >= start && offset < end {
            return end;
        }
        if end <= offset {
            return next_end;
        }
        next_end = end;
    }
    next_end
}

/// Byte range of every visual line, derived from glyph clusters.
///
/// `starts[i]` is the smallest cluster in the line; ends chain into the next
/// line's start (or the content length), which keeps wrapped lines contiguous
/// without needing the forgotton cosmic line text.
pub fn line_byte_ranges(layout: &TextLayout, content: &str) -> Vec<(usize, usize)> {
    let total = content.len();
    if layout.lines.is_empty() {
        return vec![];
    }
    let mut starts = Vec::with_capacity(layout.lines.len());
    for (i, line) in layout.lines.iter().enumerate() {
        let min_cluster = line.glyphs.iter().map(|g| g.cluster).min();
        let start = match min_cluster {
            Some(c) => c.min(total),
            None => {
                // An empty line (bare newline) starts where the previous ends.
                if i == 0 {
                    0
                } else {
                    starts[i - 1]
                }
            }
        };
        starts.push(start);
    }
    // Repair non-monotonic starts (empty lines, zero-width runs): each line
    // starts at or after the previous one.
    for i in 1..starts.len() {
        if starts[i] < starts[i - 1] {
            starts[i] = starts[i - 1];
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let e = if i + 1 < starts.len() {
                starts[i + 1].max(s)
            } else {
                total.max(s)
            };
            (s, e)
        })
        .collect()
}

/// Distance from the layout origin to the top of visual line `index`.
///
/// Accumulates each line's own height instead of multiplying one height by the
/// index: shaping stacks line boxes from zero, but nothing guarantees they all
/// measure the same, and a mixed-height layout would otherwise put the caret,
/// the probe point and the highlight band on the wrong line.
fn line_top(layout: &TextLayout, index: usize) -> f32 {
    layout
        .lines
        .iter()
        .take(index)
        .map(|line| line.height.max(1.0))
        .sum()
}

/// Visual line index containing a layout-local y.
fn line_at_y(layout: &TextLayout, y: f32) -> usize {
    if layout.lines.is_empty() {
        return 0;
    }
    if y <= 0.0 {
        return 0;
    }
    let mut top = 0.0;
    for (index, line) in layout.lines.iter().enumerate() {
        let height = line.height.max(1.0);
        if y < top + height {
            return index;
        }
        top += height;
    }
    layout.lines.len() - 1
}

/// X of a glyph's left edge in layout-local coordinates.
#[inline]
fn glyph_x(line: &crate::text::glyph::ShapedLine, glyph: &crate::text::glyph::ShapedGlyph) -> f32 {
    line.align_offset + glyph.point.x
}

/// Caret x for a byte offset inside one line: the left edge of the first glyph
/// at or after the offset, else the line end.
fn caret_x_in_line(
    line: &crate::text::glyph::ShapedLine,
    line_start: usize,
    line_end: usize,
    offset: usize,
) -> f32 {
    let offset = offset.clamp(line_start, line_end);
    for glyph in &line.glyphs {
        if glyph.cluster >= offset {
            return glyph_x(line, glyph);
        }
    }
    // Past the last glyph: end of line.
    line.glyphs
        .last()
        .map(|g| glyph_x(line, g) + g.advance)
        .unwrap_or(line.align_offset)
}

/// Maps a layout-local point to a byte offset (browser midpoint rule).
///
/// The pointer lands *between* glyphs: past a glyph's midpoint the caret goes
/// after it. Y picks the line first, so a drag sweeping down-right lands on
/// the next line's start rather than clinging to the previous line's end.
pub fn caret_at_point(layout: &TextLayout, content: &str, local: Point) -> usize {
    let total = content.len();
    if layout.lines.is_empty() || total == 0 {
        return 0;
    }
    let ranges = line_byte_ranges(layout, content);
    let idx = line_at_y(layout, local.y);
    let line = &layout.lines[idx];
    let (line_start, line_end) = ranges[idx];
    if line.glyphs.is_empty() {
        return snap_to_boundary(content, line_start);
    }
    // Left of the first glyph: line start. Right of the last glyph's end:
    // line end. Both clamp vertical overshoot onto the nearest line.
    let first_x = glyph_x(line, &line.glyphs[0]);
    if local.x <= first_x {
        return snap_to_boundary(content, line_start);
    }
    for glyph in &line.glyphs {
        let start = glyph_x(line, glyph);
        let mid = start + glyph.advance * 0.5;
        if local.x < mid {
            return snap_to_boundary(content, glyph.cluster.min(line_end).max(line_start));
        }
    }
    // Past every midpoint: the next cluster boundary, i.e. line end. Using the
    // line end (not last cluster + 1) keeps multi-byte glyphs exact.
    snap_to_boundary(content, line_end)
}

/// Expands an anchor/focus pair by granularity.
/// The display lines two offsets fall on, joined: from the first line's start to the last line's end,
/// excluding any break.
///
/// §13.5: `Line` is a granularity callers may ask for but deliberately *not* a click rung — a
/// triple-click that means "line" in a field and "paragraph" in a document is exactly the ambiguity
/// the ladder exists to remove. So the definition lives here, on the layout, and the ladder never
/// reaches it.
pub(crate) fn line_span(
    layout: &TextLayout,
    content: &str,
    anchor: usize,
    focus: usize,
) -> (usize, usize) {
    let ranges = line_byte_ranges(layout, content);
    if ranges.is_empty() {
        return (anchor.min(content.len()), focus.min(content.len()));
    }
    let line_of = |offset: usize| {
        let offset = offset.min(content.len());
        ranges
            .iter()
            .position(|(start, end)| offset >= *start && offset <= *end)
            .unwrap_or_else(|| ranges.len() - 1)
    };
    let (first, last) = if anchor <= focus {
        (line_of(anchor), line_of(focus))
    } else {
        (line_of(focus), line_of(anchor))
    };
    let start = ranges[first].0;
    let mut end = ranges[last].1;
    // The break belongs to neither line: a line selection ends before it.
    while end > start && content.as_bytes().get(end - 1) == Some(&b'\n') {
        end -= 1;
    }
    (start, end)
}

pub fn expand_selection(
    content: &str,
    selection: TextSelection,
    granularity: SelectionGranularity,
) -> TextSelection {
    let anchor = snap_to_boundary(content, selection.anchor);
    let focus = snap_to_boundary(content, selection.focus);
    match granularity {
        SelectionGranularity::Character => TextSelection { anchor, focus },
        // A display line needs the layout, so it never reaches this content-only function: the leaf
        // answers `Line` itself and only delegates the rest here. Degrading to the character pair is
        // the honest fallback for a caller that got here anyway — it selects what it was given
        // rather than a line it cannot measure.
        SelectionGranularity::Line => TextSelection { anchor, focus },
        SelectionGranularity::Word => {
            if focus >= anchor {
                let (s, _) = word_bounds(content, anchor);
                let (_, e) = word_bounds(content, focus);
                TextSelection {
                    anchor: s,
                    focus: e,
                }
            } else {
                let (_, e) = word_bounds(content, anchor);
                let (s, _) = word_bounds(content, focus);
                TextSelection {
                    anchor: e,
                    focus: s,
                }
            }
        }
        SelectionGranularity::Paragraph => {
            // A blank line ends a paragraph, as in every text editor: triple-clicking a run made of
            // two paragraphs used to select both, which is not what the gesture means. A leaf with no
            // blank line is one paragraph and still selects whole.
            let (s, e) = paragraph_bounds(content, anchor);
            if focus >= anchor {
                let (_, end) = paragraph_bounds(content, focus);
                TextSelection {
                    anchor: s,
                    focus: end.max(e),
                }
            } else {
                let (start, _) = paragraph_bounds(content, focus);
                TextSelection {
                    anchor: e.max(end_of_paragraph(content, anchor)),
                    focus: start.min(s),
                }
            }
        }
    }
}

/// The paragraph containing `offset`: a run between blank lines.
///
/// "Blank" is one newline followed by optional spaces/tabs and another newline, which is what a text
/// editor treats as a paragraph break; a wrapped line inside a paragraph does not count, because the
/// content's own newlines are the only structure a leaf has.
fn paragraph_bounds(content: &str, offset: usize) -> (usize, usize) {
    let offset = snap_to_boundary(content, offset).min(content.len());
    let (mut start, mut end) = (0, content.len());
    for (index, _) in content.match_indices('\n') {
        let after = index + 1;
        let rest = &content[after..];
        let Some(next) = rest.find('\n') else {
            continue;
        };
        if !rest[..next].trim().is_empty() {
            continue;
        }
        // The gap runs from the first newline to just past the second: a paragraph starts after it,
        // so the blank line itself belongs to neither side.
        let gap_end = after + next + 1;
        if offset < index {
            end = index;
            break;
        }
        if offset >= gap_end {
            start = gap_end;
        } else {
            // Inside the gap: the paragraph is the blank line, which selects nothing on its own.
            start = index;
            end = gap_end;
            break;
        }
    }
    (start.min(offset), end.max(offset))
}

/// The end of the paragraph containing `offset`.
fn end_of_paragraph(content: &str, offset: usize) -> usize {
    paragraph_bounds(content, offset).1
}

/// Visual line index and caret x for a byte offset.
///
/// Boundary offsets resolve downstream: the end of one wrapped line is the
/// start of the next, so the caret prefers the line it visually continues on.
/// An explicit newline byte belongs to the line it terminates.
pub fn caret_line_col(layout: &TextLayout, content: &str, offset: usize) -> Option<(usize, f32)> {
    caret_line_col_at(layout, content, offset, CaretAffinity::Downstream)
}

/// Visual line index and caret x for an offset, resolving a wrap boundary by affinity.
///
/// This is the difference between a caret that sits still and one that flips: a soft wrap gives one
/// offset two homes, and only the direction the caret arrived from says which.
pub(crate) fn caret_line_col_at(
    layout: &TextLayout,
    content: &str,
    offset: usize,
    affinity: CaretAffinity,
) -> Option<(usize, f32)> {
    if layout.lines.is_empty() {
        return None;
    }
    let offset = snap_to_boundary(content, offset);
    let ranges = line_byte_ranges(layout, content);
    let idx = match affinity {
        // The line this offset continues on: the first one that has not ended yet.
        CaretAffinity::Downstream => ranges
            .iter()
            .position(|&(_, le)| offset < le)
            .unwrap_or(ranges.len() - 1),
        // The line this offset terminates: the last one that started before it.
        CaretAffinity::Upstream => ranges.iter().rposition(|&(ls, _)| ls < offset).unwrap_or(0),
    };
    let line = &layout.lines[idx];
    let (ls, le) = ranges[idx];
    Some((idx, caret_x_in_line(line, ls, le, offset)))
}

/// Caret rectangle for an offset: full line-box height, `CARET_WIDTH` wide.
pub fn caret_rect(layout: &TextLayout, content: &str, offset: usize) -> Option<ResolvedRect> {
    caret_rect_at(layout, content, offset, CaretAffinity::Downstream)
}

/// Caret rectangle for an offset, resolving a wrap boundary by affinity.
pub(crate) fn caret_rect_at(
    layout: &TextLayout,
    content: &str,
    offset: usize,
    affinity: CaretAffinity,
) -> Option<ResolvedRect> {
    let (idx, x) = caret_line_col_at(layout, content, offset, affinity)?;
    let height = layout.lines[idx].height.max(1.0);
    Some(
        ResolvedRect::builder()
            .x(x)
            .y(line_top(layout, idx))
            .width(CARET_WIDTH)
            .height(height)
            .build(),
    )
}

/// Byte offset on a visual line at a goal x (for Up/Down movement).
pub(crate) fn offset_at_visual_line(
    layout: &TextLayout,
    content: &str,
    line_idx: usize,
    x: f32,
) -> Option<usize> {
    if layout.lines.is_empty() {
        return None;
    }
    let idx = line_idx.min(layout.lines.len() - 1);
    let height = layout.lines[idx].height.max(1.0);
    Some(caret_at_point(
        layout,
        content,
        Point::new(x, line_top(layout, idx) + height * 0.5),
    ))
}
/// Largest cluster boundary at or before `offset`.
///
/// A selection edge is a byte offset, but a highlight is pixels: an offset that landed inside a
/// cluster has no edge of its own, so the band takes the whole cluster rather than half of it.
fn cluster_floor(content: &str, offset: usize) -> usize {
    let offset = snap_to_boundary(content, offset);
    grapheme_boundaries(content)
        .into_iter()
        .take_while(|boundary| *boundary <= offset)
        .last()
        .unwrap_or(0)
}

/// Smallest cluster boundary at or after `offset` — the mirror of [`cluster_floor`].
fn cluster_ceil(content: &str, offset: usize) -> usize {
    let offset = snap_to_boundary(content, offset);
    grapheme_boundaries(content)
        .into_iter()
        .find(|boundary| *boundary >= offset)
        .unwrap_or(content.len())
}

/// One band from two caret x's, in either order.
///
/// Both edges are caret positions, so a right-to-left run reports its right edge first. The span is
/// the same either way; what must not happen is that it is dropped — an unordered `x1 > x0` test
/// silently erased every RTL run. A span narrower than half a pixel is not a band.
fn band_from_edges(x0: f32, x1: f32, top: f32, height: f32) -> Option<ResolvedRect> {
    let (left, right) = if x1 > x0 { (x0, x1) } else { (x1, x0) };
    (right - left >= 0.5).then(|| {
        ResolvedRect::builder()
            .x(left)
            .y(top)
            .width(right - left)
            .height(height)
            .build()
    })
}

/// Per-line highlight rectangles for a selection, in layout-local coordinates.
///
/// One rect per overlapped line (never a single spanning box), full line-box
/// height, collapsed selections producing nothing. Callers paint these
/// *behind* the glyphs.
///
/// Edges are snapped outward to cluster boundaries before they are turned into x positions, so a
/// range that ends inside an emoji or a combining sequence covers the whole cluster instead of
/// stretching to the next glyph's edge.
pub fn selection_rects(
    layout: &TextLayout,
    content: &str,
    selection: &TextSelection,
) -> Vec<ResolvedRect> {
    let (start, end) = selection.normalized();
    range_rects(layout, content, start, end)
}

/// The rectangles a byte range covers, one per line it crosses, behind the glyphs.
///
/// This is the one piece of arithmetic three callers share — a selection, a span's own highlight and
/// a span's own background — because all three ask the same question: *which boxes does
/// `start..end` occupy?* Edges are snapped outward to cluster boundaries before they become x
/// positions, so a range ending inside an emoji or a combining sequence covers the whole cluster
/// instead of stretching to the next glyph's edge. A range that crosses a line break produces one
/// rect per line; an empty or reversed range produces none.
pub(crate) fn range_rects(
    layout: &TextLayout,
    content: &str,
    start: usize,
    end: usize,
) -> Vec<ResolvedRect> {
    if start >= end || layout.lines.is_empty() {
        return vec![];
    }
    let start = cluster_floor(content, start);
    let end = cluster_ceil(content, end);
    let ranges = line_byte_ranges(layout, content);
    let mut rects = Vec::new();
    for (i, line) in layout.lines.iter().enumerate() {
        let (ls, le) = ranges[i];
        if end <= ls || start >= le {
            continue;
        }
        let x0 = caret_x_in_line(line, ls, le, start.max(ls));
        let x1 = caret_x_in_line(line, ls, le, end.min(le));
        let top = line_top(layout, i);
        if let Some(band) = band_from_edges(x0, x1, top, line.height) {
            rects.push(band);
        }
    }
    rects
}

/// A band behind a run's bytes, tagged with the span that colours it.
///
/// `span` is the index into the run's `TextSpan` list, or `None` for a piece the run itself paints —
/// a selection band with no span of its own, which takes the run's `selection_fill` or the engine
/// default. A span's own background also produces bands, and those always name their span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanBand {
    pub rect: ResolvedRect,
    pub span: Option<usize>,
}

/// The selection's bands, per styled span.
///
/// The per-line bands (`selection_rects`) are the base; a span that carries
/// its own `selection_fill` overlays exactly the bytes it owns, clipped to
/// the selection — the paint walk stamps the base first and the span pieces
/// over it, both behind the glyphs. Spans without their own colour produce
/// no piece: the base band already covers them.
pub(crate) fn selection_bands(
    layout: &TextLayout,
    content: &str,
    selection: &TextSelection,
    spans: &[super::config::TextSpan],
) -> Vec<SpanBand> {
    let mut bands: Vec<SpanBand> = selection_rects(layout, content, selection)
        .into_iter()
        .map(|rect| SpanBand { rect, span: None })
        .collect();
    let (sel_start, sel_end) = selection.normalized();
    if sel_start >= sel_end || layout.lines.is_empty() {
        return bands;
    }
    for (index, span) in spans.iter().enumerate() {
        if span.selection_fill.is_none() {
            continue;
        }
        let start = span.start.max(sel_start);
        let end = span.end.min(sel_end);
        for rect in range_rects(layout, content, start, end) {
            bands.push(SpanBand {
                rect,
                span: Some(index),
            });
        }
    }
    bands
}

/// The bands painted behind styled spans that state their own `background`.
///
/// Declaration order is paint order, so an overlap is decided by the same rule the style cascade
/// uses: the later span wins. The colour is not resolved here — the caller reads
/// `spans[band.span].background` — so this stays geometry, and a paragraph whose only change is a
/// highlight colour paints from the layout it already shaped.
pub fn background_bands(
    layout: &TextLayout,
    content: &str,
    spans: &[super::config::TextSpan],
) -> Vec<SpanBand> {
    let mut bands = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        if span.background.is_none() {
            continue;
        }
        for rect in range_rects(layout, content, span.start, span.end) {
            bands.push(SpanBand {
                rect,
                span: Some(index),
            });
        }
    }
    bands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_bounds_select_words_and_runs() {
        assert_eq!(word_bounds("hello world", 1), (0, 5));
        assert_eq!(word_bounds("hello world", 7), (6, 11));
        // Whitespace selects the whitespace run.
        assert_eq!(word_bounds("a  b", 1), (1, 3));
        // Empty content is safe.
        assert_eq!(word_bounds("", 0), (0, 0));
        // End of content probes the last word.
        assert_eq!(word_bounds("hello", 5), (0, 5));
        // UAX#29 keeps contractions together.
        assert_eq!(word_bounds("don't stop", 1), (0, 5));
    }

    #[test]
    fn grapheme_steps_never_split_clusters() {
        let content = "a🇫🇷b";
        assert_eq!(move_grapheme(content, 0, 1), 1);
        // The flag is one grapheme: stepping right from inside it exits whole.
        assert_eq!(move_grapheme(content, 2, 1), content.len() - 1);
        assert_eq!(move_grapheme(content, content.len(), -1), content.len() - 1);
        assert_eq!(move_grapheme(content, 1, -1), 0);
        assert_eq!(move_grapheme(content, 0, -1), 0);
    }

    #[test]
    fn word_edges_jump_words() {
        let content = "hello  brave world";
        // Inside a word: stop at its edge.
        assert_eq!(word_edge(content, 2, -1), 0);
        assert_eq!(word_edge(content, 2, 1), 5);
        // At a word start going left: previous word start, skipping spaces.
        assert_eq!(word_edge(content, 7, -1), 0);
        // From a word end going right: next word end, skipping spaces.
        assert_eq!(word_edge(content, 5, 1), 12);
        // Ends clamp to the content.
        assert_eq!(word_edge(content, 0, -1), 0);
        assert_eq!(word_edge(content, content.len(), 1), content.len());
    }
}

// Shaping-dependent tests: the stub engine (no `text`) produces
// empty layouts, so anything needing real shaping gates on the feature.
#[cfg(all(test, feature = "text"))]
mod shaping_tests {
    use super::*;
    use crate::text::TextContext;
    use riode_core::foundation::Constraints;

    fn context() -> TextContext {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        ctx
    }

    pub(super) fn shape(content: &str, width: f32) -> (TextContext, std::sync::Arc<TextLayout>) {
        let ctx = context();
        let cfg = crate::text::TextConfig {
            content: content.to_string(),
            size: 16.0,
            ..crate::text::TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(width, f32::INFINITY), false);
        (ctx, layout)
    }

    #[test]
    fn caret_starts_and_ends_at_edges() {
        let (_ctx, layout) = shape("hello", 400.0);
        assert_eq!(layout.lines.len(), 1);
        let start = caret_at_point(&layout, "hello", Point::new(-100.0, 5.0));
        assert_eq!(start, 0);
        let end = caret_at_point(&layout, "hello", Point::new(10000.0, 5.0));
        assert_eq!(end, 5);
    }
    #[test]
    fn a_wrap_boundary_belongs_to_the_line_the_caret_came_from() {
        let content = "Aurora wraps this paragraph to the box width and keeps rhythm";
        let (_ctx, layout) = shape(content, 160.0);
        let ranges = line_byte_ranges(&layout, content);
        assert!(ranges.len() > 1);
        // The offset where line 0 ends and line 1 begins: one byte offset, two homes.
        let boundary = ranges[1].0;
        let down = caret_line_col_at(&layout, content, boundary, CaretAffinity::Downstream);
        let up = caret_line_col_at(&layout, content, boundary, CaretAffinity::Upstream);
        assert_eq!(down.map(|(line, _)| line), Some(1));
        assert_eq!(up.map(|(line, _)| line), Some(0));
        // And the drawn caret follows the same choice, or a caret that moved down would be painted
        // back on the line it left.
        let down_rect = caret_rect_at(&layout, content, boundary, CaretAffinity::Downstream);
        let up_rect = caret_rect_at(&layout, content, boundary, CaretAffinity::Upstream);
        assert!(down_rect.expect("downstream caret").y > up_rect.expect("upstream caret").y);
    }

    #[test]
    fn affinity_is_the_default_resolution_everywhere_else() {
        let content = "Aurora wraps this paragraph to the box width and keeps rhythm";
        let (_ctx, layout) = shape(content, 160.0);
        let boundary = line_byte_ranges(&layout, content)[1].0;
        // `caret_line_col`/`caret_rect` keep their old meaning: a boundary continues downstream.
        assert_eq!(
            caret_line_col(&layout, content, boundary),
            caret_line_col_at(&layout, content, boundary, CaretAffinity::Downstream)
        );
        assert_eq!(
            caret_rect(&layout, content, boundary),
            caret_rect_at(&layout, content, boundary, CaretAffinity::Downstream)
        );
    }

    #[test]
    fn caret_monotonic_across_line() {
        let (_ctx, layout) = shape("hello world", 400.0);
        let mut last = 0;
        let mut x = 0.0;
        while x < 400.0 {
            let c = caret_at_point(&layout, "hello world", Point::new(x, 5.0));
            assert!(c >= last, "caret moved backwards at x={x}");
            last = c;
            x += 2.0;
        }
        assert_eq!(last, "hello world".len());
    }
    #[test]
    fn caret_picks_line_by_y() {
        let content = "Aurora wraps this paragraph to the box width and keeps rhythm";
        let (_ctx, layout) = shape(content, 160.0);
        assert!(layout.lines.len() > 1);
        let h = layout.lines[0].height;
        let ranges = line_byte_ranges(&layout, content);
        let first = caret_at_point(&layout, content, Point::new(4.0, h * 0.5));
        let second = caret_at_point(&layout, content, Point::new(4.0, h * 1.5));
        assert_eq!(first, ranges[0].0);
        assert_eq!(second, ranges[1].0);
        // Below the last line clamps to the last line, then maps x normally:
        // far right lands at the content end, an interior x inside it.
        let below_end = caret_at_point(&layout, content, Point::new(10000.0, h * 50.0));
        assert_eq!(below_end, content.len());
        let below_inside = caret_at_point(&layout, content, Point::new(4.0, h * 50.0));
        let last_range = ranges[ranges.len() - 1];
        assert!(
            below_inside >= last_range.0 && below_inside <= last_range.1,
            "below-line click stays on the last line"
        );
    }
    #[test]
    fn caret_rect_tracks_offset() {
        let content = "Aurora wraps this paragraph to the box width and keeps rhythm";
        let (_ctx, layout) = shape(content, 160.0);
        let h = layout.lines[0].height;
        let ranges = line_byte_ranges(&layout, content);
        let r0 = caret_rect(&layout, content, ranges[0].0).expect("caret");
        assert_eq!((r0.y, r0.height), (0.0, h));
        assert_eq!(r0.width, CARET_WIDTH);
        let r1 = caret_rect(&layout, content, ranges[1].0).expect("caret");
        assert_eq!((r1.y, r1.height), (h, h));
        // Boundary offsets resolve downstream onto the next line.
        let (idx, _) = caret_line_col(&layout, content, ranges[1].0).expect("line");
        assert_eq!(idx, 1);
        // Up/Down round-trips through a goal x.
        let (_, x) = caret_line_col(&layout, content, ranges[0].0 + 2).expect("line");
        let down = offset_at_visual_line(&layout, content, 1, x).expect("offset");
        let back = offset_at_visual_line(&layout, content, 0, x).expect("offset");
        let (ri, _) = caret_line_col(&layout, content, down).expect("line");
        assert_eq!(ri, 1);
        let (r0i, _) = caret_line_col(&layout, content, back).expect("line");
        assert_eq!(r0i, 0);
    }
    #[test]
    fn selection_rects_span_lines() {
        let content = "Aurora wraps this paragraph to the box width and keeps rhythm";
        let (_ctx, layout) = shape(content, 160.0);
        assert!(layout.lines.len() > 1);
        let full = TextSelection {
            anchor: 0,
            focus: content.len(),
        };
        let rects = selection_rects(&layout, content, &full);
        assert_eq!(rects.len(), layout.lines.len());
        for r in &rects {
            assert!(r.width > 0.0 && r.height > 0.0);
        }
        // Collapsed selection highlights nothing.
        let collapsed = TextSelection::collapsed(3);
        assert!(selection_rects(&layout, content, &collapsed).is_empty());
        // Partial range touches a subset of lines.
        let ranges = line_byte_ranges(&layout, content);
        let partial = TextSelection {
            anchor: ranges[0].0,
            focus: ranges[0].1,
        };
        let rects = selection_rects(&layout, content, &partial);
        assert_eq!(rects.len(), 1);
    }

    /// An edge inside a cluster has no pixel of its own: the band takes the whole cluster, so a
    /// combining sequence or a ZWJ emoji is never half-highlighted.
    #[test]
    fn a_band_edge_inside_a_cluster_snaps_to_the_cluster() {
        // `e` + combining acute: bytes 0..3 are one cluster, then `x`.
        let content = "e\u{301}x";
        assert_eq!(cluster_floor(content, 1), 0);
        assert_eq!(cluster_ceil(content, 1), 3);
        // At a boundary the snap is the identity, in both directions.
        assert_eq!(cluster_floor(content, 3), 3);
        assert_eq!(cluster_ceil(content, 0), 0);
        // A mid-cluster range covers the cluster rather than stretching past it.
        let (_ctx, layout) = shape(content, 400.0);
        let mid = TextSelection {
            anchor: 1,
            focus: 4,
        };
        let rects = selection_rects(&layout, content, &mid);
        assert_eq!(rects.len(), 1);
        let whole = TextSelection {
            anchor: 0,
            focus: 4,
        };
        assert_eq!(rects, selection_rects(&layout, content, &whole));
    }

    /// A right-to-left run reports its right edge first. The band is the same span either way; the
    /// bug this pins is that the span used to be dropped entirely.
    #[test]
    fn a_reversed_span_is_painted_not_dropped() {
        let band = band_from_edges(100.0, 60.0, 12.0, 20.0).expect("a reversed span is a band");
        assert_eq!(
            (band.x, band.width, band.y, band.height),
            (60.0, 40.0, 12.0, 20.0)
        );
        // And a degenerate one is not.
        assert!(band_from_edges(60.0, 60.2, 0.0, 20.0).is_none());
    }

    /// Triple-click means one paragraph. Before this the gesture took the whole leaf, so a run made
    /// of two paragraphs selected both — the bug this pins.
    #[test]
    fn paragraph_granularity_stops_at_a_blank_line() {
        let content = "first paragraph\nstill first\n\nsecond paragraph\nstill second";
        let second = content.find("second").expect("marker") + 2;
        let (a, f) = expand_selection(
            content,
            TextSelection::collapsed(second),
            SelectionGranularity::Paragraph,
        )
        .normalized();
        assert_eq!(a, content.find("second").expect("marker"));
        assert_eq!(f, content.len(), "the second paragraph runs to the end");
        assert!(
            !content[a..f].contains("first paragraph"),
            "the first paragraph stays out"
        );

        let first = content.find("still first").expect("marker") + 3;
        let (a, f) = expand_selection(
            content,
            TextSelection::collapsed(first),
            SelectionGranularity::Paragraph,
        )
        .normalized();
        assert_eq!(a, 0);
        assert_eq!(
            f,
            content.find("\n\n").expect("blank line"),
            "the first paragraph ends at the blank line"
        );
    }

    /// A leaf with no blank line is still one paragraph, so the gesture keeps its old behaviour when
    /// the content has no paragraph structure.
    #[test]
    fn a_single_paragraph_leaf_still_selects_whole() {
        let content = "one run with no blank line at all";
        let at = content.find("blank").expect("marker");
        let (a, f) = expand_selection(
            content,
            TextSelection::collapsed(at),
            SelectionGranularity::Paragraph,
        )
        .normalized();
        assert_eq!((a, f), (0, content.len()));
    }
}

#[cfg(all(test, feature = "text"))]
mod span_band_tests {
    use super::shaping_tests::shape;
    use super::*;
    use crate::text::config::TextSpan;
    use riode_core::foundation::{Color, Solid};

    fn span_selection(content_len: usize) -> TextSelection {
        TextSelection {
            anchor: 0,
            focus: content_len,
        }
    }

    #[test]
    fn a_span_without_its_own_colour_produces_no_piece() {
        let (_ctx, layout) = shape("hello world", 400.0);
        let spans = vec![TextSpan {
            start: 0,
            end: 5,
            ..TextSpan::default()
        }];
        let bands = selection_bands(&layout, "hello world", &span_selection(11), &spans);
        assert!(
            bands.iter().all(|band| band.span.is_none()),
            "no colour, no overlay piece"
        );
    }

    #[test]
    fn a_span_with_a_colour_overlays_its_own_bytes() {
        let (_ctx, layout) = shape("hello world", 400.0);
        let spans = vec![TextSpan {
            start: 6,
            end: 11,
            selection_fill: Some(riode_core::foundation::Chain::collect([Solid::new(
                Color::BLACK,
            )])),
            ..TextSpan::default()
        }];
        let bands = selection_bands(&layout, "hello world", &span_selection(11), &spans);
        assert_eq!(bands.iter().filter(|b| b.span.is_some()).count(), 1);
        let base = bands
            .iter()
            .find(|b| b.span.is_none())
            .expect("the base band");
        let piece = bands
            .iter()
            .find(|b| b.span.is_some())
            .expect("the span piece");
        // The piece covers only the span's bytes: narrower than the base, and
        // its left edge is past the base's left edge.
        assert!(
            piece.rect.width < base.rect.width,
            "the piece is the span's bytes only"
        );
        assert!(
            piece.rect.x > base.rect.x,
            "the piece starts where the span starts"
        );
        assert!(piece.rect.width > 0.0);
    }

    #[test]
    fn a_background_covers_its_bytes_and_nothing_else() {
        // The same arithmetic a selection uses, asked about a span instead: a paragraph marks one word
        // and the band it stamps is that word, not the line.
        let (_ctx, layout) = shape("hello world", 400.0);
        let spans = vec![
            TextSpan::new(6, 11).background(riode_core::foundation::Chain::collect([Solid::new(
                Color::BLACK,
            )])),
        ];
        let bands = background_bands(&layout, "hello world", &spans);
        assert_eq!(bands.len(), 1, "one line, one band: {bands:?}");
        assert_eq!(
            bands[0].span,
            Some(0),
            "the band names the span that colours it"
        );
        let whole = range_rects(&layout, "hello world", 0, 11);
        assert!(
            bands[0].rect.width < whole[0].width,
            "the band covered the whole line ({:?}) instead of the word",
            bands[0].rect
        );
        assert!(
            bands[0].rect.x > whole[0].x,
            "the band starts where the word starts"
        );
    }

    #[test]
    fn a_span_without_a_background_bands_nothing() {
        let (_ctx, layout) = shape("hello world", 400.0);
        let spans = vec![TextSpan::new(6, 11).weight(700)];
        assert!(background_bands(&layout, "hello world", &spans).is_empty());
    }

    #[test]
    fn a_background_across_a_line_break_bands_each_line() {
        // A highlight that wraps is one span and two boxes; a caller that painted one would leave the
        // second line bare.
        let content = "one two three four five six seven eight nine ten eleven twelve thirteen";
        let (_ctx, layout) = shape(content, 90.0);
        assert!(
            layout.lines.len() > 1,
            "the paragraph must wrap for this to mean anything"
        );
        let spans = vec![TextSpan::new(0, content.len()).background(
            riode_core::foundation::Chain::collect([Solid::new(Color::BLACK)]),
        )];
        let bands = background_bands(&layout, content, &spans);
        assert_eq!(
            bands.len(),
            layout.lines.len(),
            "one band per crossed line, {} lines",
            layout.lines.len()
        );
    }

    #[test]
    fn a_colour_change_does_not_join_the_shaping_cache() {
        // Same rule as the handler: two spans differing only in selection
        // colour are the same style for the cache.
        let a = TextSpan {
            start: 0,
            end: 5,
            color: Some(Color::BLACK),
            ..TextSpan::default()
        };
        let mut b = a.clone();
        b.selection_fill = Some(riode_core::foundation::Chain::collect([Solid::new(
            Color::BLACK,
        )]));
        assert_ne!(a, b, "the colour is part of the span's identity");
    }
}
// Shaping-dependent, like the other text probes: the stub engine produces no clusters to anchor a
// caret to, so this module is a `text` test rather than a test of the stub.
#[cfg(all(test, feature = "text"))]
#[path = "caret_anchor_tests.rs"]
mod caret_anchor_tests;
