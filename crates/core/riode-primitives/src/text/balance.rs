// Single responsibility: Balanced line breaking for headings — a width search
// over the greedy break, scored by line-length raggedness.

use super::config::TextShapeParams;
use super::layout::TextLayout;
#[cfg(feature = "text-runtime")]
use super::shape::shape_at_width;
use super::engine::ParleyEngine;
use super::wrap::TextWrap;

/// Balanced wrap width for headings: the candidate width in
/// `[min_content, avail]` whose greedy break has the most even line lengths.
///
/// Only runs when the greedy break at `avail` yields 2–6 lines (heading
/// scope); otherwise returns `avail` untouched. Candidates shape directly
/// (bypassing the shared cache) with `Wrap` semantics to avoid recursion;
/// the caller caches the final balanced layout under the offered width, so
/// this search runs only on a cache miss. Score is line-length raggedness
/// (`max − min`); ties prefer the wider width for reflow stability.
#[cfg(feature = "text-runtime")]
pub(crate) fn balance_best_width(
    engine: &ParleyEngine,
    fcx: &mut parley::FontContext,
    text: &str,
    params: &TextShapeParams,
    avail: f32,
) -> f32 {
    const MAX_BALANCED_LINES: usize = 6;
    const CANDIDATES: usize = 10;

    let mut probe = *params;
    probe.wrap = TextWrap::Wrap;
    let greedy = shape_at_width(engine, fcx, text, &probe, Some(avail));
    let target_count = greedy.lines.len();
    if !(2..=MAX_BALANCED_LINES).contains(&target_count) {
        return avail;
    }
    let unbounded = shape_at_width(engine, fcx, text, &probe, None);
    let min_w = crate::text::min_content::min_inline_width(text, &unbounded.lines)
        .min(avail)
        .max(1.0);
    // Degenerate (empty or single unbreakable run): nothing to even out.
    if min_w >= avail - 0.5 {
        return avail;
    }

    let mut best_w = avail;
    let mut best_ragged = line_raggedness(&greedy);
    for i in 0..CANDIDATES {
        let w = min_w + (avail - min_w) * (i as f32) / (CANDIDATES as f32);
        let layout = shape_at_width(engine, fcx, text, &probe, Some(w));
        if layout.lines.len() != target_count || layout.lines.len() < 2 {
            continue;
        }
        let ragged = line_raggedness(&layout);
        // Strictly-better only: ties keep the wider (earlier-found, since
        // candidates ascend) width.
        if ragged < best_ragged - 0.5 {
            best_ragged = ragged;
            best_w = w;
        }
    }
    best_w
}

/// Spread between the longest and shortest line of a layout.
#[cfg(feature = "text-runtime")]
fn line_raggedness(layout: &TextLayout) -> f32 {
    let mut min = f32::INFINITY;
    let mut max = 0.0_f32;
    for line in &layout.lines {
        let w: f32 = line.glyphs.iter().map(|g| g.advance).sum();
        min = min.min(w);
        max = max.max(w);
    }
    if min.is_finite() {
        (max - min).max(0.0)
    } else {
        0.0
    }
}
