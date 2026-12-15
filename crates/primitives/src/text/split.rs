// Responsibility: SplitText boundaries — granularity parsing and per-piece layout rects.
//
//! The `split=` grammar on a text run: it declares the granularity the run
//! divides into for animation — `"chars"`, `"words"`, or `"lines"`. Splitting
//! is a *paint indexing* problem, never a DOM mutation: shaping already
//! emitted positioned glyphs keyed by cluster byte offsets, so a piece is a
//! maximal group of glyphs that share one boundary key, plus the box its
//! glyphs sit in.
//!
//! [`split_pieces`] is the boundary math every consumer shares: the paint
//! stage clips glyph groups per piece (`mask=` semantics), and an animation
//! drives the pieces through their `index`/`count` and `rect` — the same
//! index/count contract [`riode_core::anim::Stagger`] delays over.

use super::glyph::{ShapedGlyph, ShapedLine};
use super::layout::TextLayout;
use riode_core::foundation::ResolvedRect;
use unicode_segmentation::UnicodeSegmentation;

/// The granularity a text run splits into for animation.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum SplitGranularity {
    /// One piece per shaped cluster — a grapheme, or a ligature covering
    /// several characters: the smallest unit shaping gives a byte offset for.
    #[default]
    Chars,
    /// One piece per word; whitespace joins the word before it, so a
    /// two-word run is two pieces and no zero-width piece exists.
    Words,
    /// One piece per visual line band.
    Lines,
}

fn parse_split(s: &str) -> Option<SplitGranularity> {
    match s.trim().to_lowercase().as_str() {
        "chars" | "char" | "characters" => Some(SplitGranularity::Chars),
        "words" | "word" => Some(SplitGranularity::Words),
        "lines" | "line" => Some(SplitGranularity::Lines),
        _ => None,
    }
}

riode_core::parse_string_enum!(
    SplitGranularity,
    parse_split,
    SplitGranularity::Chars,
    "bad split"
);

/// One animatable piece of a split text run.
///
/// `start`/`end` are byte offsets into the run's content — the same space
/// the selection and caret speak in. `rect` is the piece's box in
/// layout-local coordinates, the space selection bands paint in.
/// `index`/`count` are the stagger contract: [`riode_core::anim::Stagger`]
/// maps an index to its delay.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SplitPiece {
    /// Position of this piece within the run, in reading order.
    pub index: usize,
    /// How many pieces the run split into.
    pub count: usize,
    /// First content byte the piece covers.
    pub start: usize,
    /// End of the byte range (exclusive).
    pub end: usize,
    /// The piece's box: glyphs clip to it (`mask=`), entrances move it.
    pub rect: ResolvedRect,
}

/// Splits a shaped layout into [`SplitPiece`]s at the given granularity.
///
/// Pure boundary math over data shaping already produced — no second
/// shaping pass, no new element, no relayout.
pub fn split_pieces(
    layout: &TextLayout,
    content: &str,
    granularity: SplitGranularity,
) -> Vec<SplitPiece> {
    if layout.lines.is_empty() {
        return Vec::new();
    }
    let line_ranges = super::line_byte_ranges(layout, content);
    let words = word_table(content);
    let mut pieces: Vec<SplitPiece> = Vec::new();
    let mut top = 0.0;
    for (line_idx, line) in layout.lines.iter().enumerate() {
        let (line_start, line_end) = line_ranges[line_idx];
        let line_end_x = line
            .glyphs
            .iter()
            .map(|g| glyph_x(line, g) + g.advance)
            .fold(line.align_offset, f32::max);
        let runs = boundary_runs(line, granularity, &words);
        for (i, (key, group)) in runs.iter().enumerate() {
            let first = group[0];
            let last = group[group.len() - 1];
            let (mut left, mut right) = match granularity {
                SplitGranularity::Lines => (line.align_offset, line_end_x),
                _ => (glyph_x(line, first), glyph_x(line, last) + last.advance),
            };
            // Extend to the next piece's left edge so kerning that pulls a
            // glyph's ink across the boundary is never clipped mid-ink.
            if granularity != SplitGranularity::Lines {
                if let Some(next) = runs.get(i + 1).and_then(|(_, g)| g.first()) {
                    let edge = glyph_x(line, next);
                    if edge > left {
                        right = right.max(edge.min(line_end_x));
                    }
                }
            }
            if right < left {
                std::mem::swap(&mut left, &mut right);
            }
            let clusters = group.iter().map(|g| g.cluster.min(content.len()));
            let start = clusters.clone().min().unwrap_or(line_start).min(line_end);
            let end = clusters
                .max()
                .map(|c| (c + cluster_len(content, c)).min(line_end))
                .unwrap_or(line_end);
            pieces.push(SplitPiece {
                index: pieces.len(),
                count: 0,
                start,
                end: end.max(start),
                rect: ResolvedRect::builder()
                    .x(left)
                    .y(top)
                    .width(right - left)
                    .height(line.height.max(1.0))
                    .build(),
            });
            let _ = *key;
        }
        top += line.height.max(1.0);
    }
    let count = pieces.len();
    for piece in &mut pieces {
        piece.count = count;
    }
    pieces
}

/// The clip a piece paints through under a `mask` granularity: the mask
/// band containing the piece's centre, intersected with the piece's own
/// rect. `None` means the piece paints nothing.
pub fn mask_clip(piece: &SplitPiece, bands: &[SplitPiece]) -> Option<ResolvedRect> {
    let cx = piece.rect.x + piece.rect.width / 2.0;
    let cy = piece.rect.y + piece.rect.height / 2.0;
    bands
        .iter()
        .find(|band| {
            cx >= band.rect.x
                && cx <= band.rect.x + band.rect.width
                && cy >= band.rect.y
                && cy <= band.rect.y + band.rect.height
        })
        .and_then(|band| intersect(&piece.rect, &band.rect))
}

fn intersect(a: &ResolvedRect, b: &ResolvedRect) -> Option<ResolvedRect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x1 > x0 && y1 > y0).then(|| {
        ResolvedRect::builder()
            .x(x0)
            .y(y0)
            .width(x1 - x0)
            .height(y1 - y0)
            .build()
    })
}

fn glyph_x(line: &ShapedLine, glyph: &ShapedGlyph) -> f32 {
    line.align_offset + glyph.point.x
}

fn cluster_len(content: &str, byte: usize) -> usize {
    content
        .get(byte..)
        .and_then(|s| s.chars().next())
        .map_or(1, char::len_utf8)
}

/// Table mapping every word-bound chunk of `content` to its word id
/// `(start, end, id)`. Whitespace joins the preceding word; leading
/// whitespace adopts the first word's id, so no zero-word piece exists.
fn word_table(content: &str) -> Vec<(usize, usize, usize)> {
    let mut table: Vec<(usize, usize, usize)> = Vec::new();
    let mut word: usize = usize::MAX;
    for (start, chunk) in content.split_word_bound_indices() {
        if chunk.chars().any(|c| !c.is_whitespace()) {
            word = word.wrapping_add(1);
        }
        table.push((start, start + chunk.len(), word));
    }
    if let Some(first) = table.iter().find(|e| e.2 != usize::MAX).map(|e| e.2) {
        for entry in &mut table {
            if entry.2 == usize::MAX {
                entry.2 = first;
            }
        }
    }
    table
}

fn byte_key(words: &[(usize, usize, usize)], byte: usize) -> usize {
    words
        .iter()
        .find(|(s, e, _)| byte >= *s && byte < *e)
        .map_or(0, |&(_, _, id)| id)
}

/// Groups a line's glyphs into maximal visual runs sharing one boundary
/// key: the line (`Lines`), the cluster byte (`Chars`), or the word id
/// (`Words`). Returned in visual order as `(key, glyphs)`.
fn boundary_runs<'a>(
    line: &'a ShapedLine,
    granularity: SplitGranularity,
    words: &[(usize, usize, usize)],
) -> Vec<(usize, Vec<&'a ShapedGlyph>)> {
    let mut runs: Vec<(usize, Vec<&'a ShapedGlyph>)> = Vec::new();
    for glyph in &line.glyphs {
        let key = match granularity {
            SplitGranularity::Lines => 0,
            SplitGranularity::Chars => glyph.cluster,
            SplitGranularity::Words => byte_key(words, glyph.cluster),
        };
        match runs.last_mut() {
            Some((k, group)) if *k == key => group.push(glyph),
            _ => runs.push((key, vec![glyph])),
        }
    }
    runs
}

#[cfg(test)]
#[path = "split_tests.rs"]
mod tests;
