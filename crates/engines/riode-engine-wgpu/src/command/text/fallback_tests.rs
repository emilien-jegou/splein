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

/// The UI face still maps no emoji, which is why the colour class needs a fallback *face* and not just
/// a page.
///
/// This used to stand in for the colour probe — no face in the tree shipped a colour table, so the
/// path could not be driven. `assets/noto-color-emoji.ttf` changed that (`colour_tests.rs` drives it
/// end to end), and what is left here is the other half of the fact: text in this project's own face
/// reaches an emoji codepoint as `.notdef`, so an app that wants emoji resolves to a second face.
#[test]
fn the_shipped_ui_face_maps_no_emoji_so_emoji_needs_a_second_face() {
    let charmap = charmap();
    for emoji in ['\u{1F600}', '\u{1F680}'] {
        assert_eq!(
            charmap.map(emoji),
            0,
            "the shipped UI face gained {emoji}: the fallback chain can drop its emoji arm"
        );
    }
}
