// Responsibility: The coverage fallback's classes — a bitmap too large for the CPU cache, a glyph the
// atlas refuses, and the colour class that has no representation yet.

use super::probe_support::*;
use super::super::GlyphRasterizer;
use std::sync::Arc;

/// A bitmap the CPU cache cannot hold.
///
/// A pinned budget is what a memory-bounded target asks for, and the analytic path used to store
/// the coverage and then read it back out of the cache — where an entry over the cap is not
/// retained, so the read-back missed and the glyph vanished. Every glyph, blank, at exactly the
/// budget an embedded build sets. The store now hands back what it cannot retain, and the emit
/// path draws from that.
#[test]
fn a_budget_too_small_for_the_bitmaps_still_draws_the_text() {
    pollster::block_on(async {
        let gpu = headless().await;
        let run = Arc::new(run());
        let generous = draw(
            &gpu,
            &GlyphRasterizer::new(),
            &mut atlas_for(&gpu),
            &run,
            (12.0, 40.0),
        )
        .glyph_verts
        .len();
        assert!(generous > 0, "the unbounded arm draws nothing to compare against");

        // 64 B holds no glyph at all: every bitmap bypasses the cache.
        let drawn = draw(&gpu, &pinned(64), &mut atlas_for(&gpu), &run, (12.0, 40.0))
            .glyph_verts
            .len();
        assert_eq!(
            drawn, generous,
            "a bitmap the CPU cache cannot hold left a hole in the run"
        );
    });
}

/// A glyph the atlas refuses because every page is full.
///
/// The refusal is defined — one frame without that glyph, a repack owed to the next — and what
/// this probe pins is that it is not silent: no vertices, *and* a counter that says why.
#[test]
fn a_full_atlas_refuses_visibly_instead_of_drawing_an_empty_cell() {
    pollster::block_on(async {
        let gpu = headless().await;
        let mut atlas = atlas_for(&gpu);
        let pages = fill_every_page(&gpu, &mut atlas);
        assert!(pages > 1, "the probe did not grow the atlas past one page");
        let refused_before = atlas.refused();

        let run = Arc::new(run());
        let batch = draw(&gpu, &GlyphRasterizer::new(), &mut atlas, &run, (12.0, 40.0));
        assert_eq!(
            batch.glyph_verts.len(),
            0,
            "a refused glyph must not draw an empty cell"
        );
        assert_eq!(
            atlas.refused() - refused_before,
            run.lines[0].glyphs.len() as u64,
            "every refused glyph is counted once, which is what makes the blank explicable"
        );
    });
}

/// The class with no representation to fall back to.
///
/// A colour glyph (an emoji) reaches the rasterizer with an RGBA payload the coverage compositor
/// cannot consume, and no face in this repository ships a colour table — so the assertion that
/// stands in for its probe is this one: the shipped face maps no emoji, which is why the class is
/// recorded as a gap in `roadmap/architecture-text.md` Phase 4 rather than closed here. It fails
/// the day a face with colour glyphs is added, which is the day that probe becomes writable.
#[test]
fn the_colour_class_has_no_face_here_to_witness_it() {
    let charmap = charmap();
    for emoji in ['\u{1F600}', '\u{1F680}'] {
        assert_eq!(
            charmap.map(emoji),
            0,
            "the shipped face gained {emoji}, so the colour class can be probed now"
        );
    }
}
