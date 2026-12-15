// Responsibility: Pins that a caret sits on a boundary the shaper reported — never between two
// glyphs' x positions, and never inside a cluster the shaper merged.

use super::*;

/// One shaped paragraph of the shipped face: its layout, and the content that produced it.
fn shaped(content: &str) -> (std::sync::Arc<TextLayout>, String) {
    let ctx = crate::text::TextContext::new();
    ctx.load_font(crate::text::DEFAULT_FONT);
    let cfg = crate::text::TextConfig {
        content: content.to_string(),
        size: 16.0,
        ..crate::text::TextConfig::default()
    };
    let layout = ctx.shape_config(
        &cfg,
        riode_core::foundation::Constraints::loose(400.0, f32::INFINITY),
        false,
    );
    (layout, content.to_string())
}

/// Every x the caret can take is a glyph's own edge, or the line's end.
///
/// This is the anti-interpolation half of T04: a caret drawn at `last_cluster * average_advance` or
/// at a fraction of the line's width looks right on Latin text and drifts on every glyph whose
/// advance is not the average. The model in this file reads the shaper's clusters, so every position
/// it can hand back is an anchor the shaper produced.
#[test]
fn every_caret_position_is_a_glyph_anchor() {
    for content in ["office", "Hello, world", "e\u{301}clair", "a\u{301}b"] {
        let (layout, text) = shaped(content);
        let ranges = line_byte_ranges(&layout, &text);
        for (i, line) in layout.lines.iter().enumerate() {
            let (start, end) = ranges[i];
            let anchors: Vec<f32> = line
                .glyphs
                .iter()
                .map(|glyph| line.align_offset + glyph.point.x)
                .chain(
                    line.glyphs
                        .last()
                        .map(|g| line.align_offset + g.point.x + g.advance),
                )
                .collect();
            for offset in start..=end {
                let x = caret_x_in_line(line, start, end, offset);
                assert!(
                    anchors.iter().any(|anchor| (anchor - x).abs() < 1e-4),
                    "{content:?} offset {offset}: caret at {x} is not one of {anchors:?}"
                );
            }
        }
    }
}

/// And it never moves backwards as the offset advances along a line.
#[test]
fn a_caret_advances_monotonically_through_a_line() {
    let (layout, text) = shaped("office 12/34");
    let ranges = line_byte_ranges(&layout, &text);
    let line = &layout.lines[0];
    let (start, end) = ranges[0];
    let mut previous = f32::NEG_INFINITY;
    for offset in start..=end {
        let x = caret_x_in_line(line, start, end, offset);
        assert!(
            x >= previous - 1e-4,
            "offset {offset} put the caret at {x}, behind {previous}"
        );
        previous = x;
    }
}

/// The granularity the caret model assumes: the shaper's clusters and the grapheme boundaries are
/// the same set, for the face this project ships.
///
/// `snap_to_boundary` snaps a logical offset to a *grapheme* boundary, while the visual side anchors
/// at *glyph clusters*. Those two sets agreeing is what keeps the model honest — and it holds here
/// because Inter's default features do not ligate `fi`/`ffi`, and a combining mark merges into its
/// base's glyph. If a face that ligates is loaded (an app supplies its own, and the default is not
/// the only face the toolkit accepts), the sets stop agreeing and this test is the one that says so:
/// a `fi` ligature is one glyph with two grapheme boundaries inside it.
#[test]
fn the_shipped_face_reports_a_cluster_per_grapheme() {
    for content in ["fi", "office", "e\u{301}", "a\u{301}b"] {
        let (layout, text) = shaped(content);
        let mut clusters: Vec<usize> = layout
            .lines
            .iter()
            .flat_map(|line| line.glyphs.iter().map(|g| g.cluster))
            .collect();
        clusters.dedup();
        let mut graphemes = grapheme_boundaries(&text);
        graphemes.pop();
        assert_eq!(
            clusters, graphemes,
            "{content:?} shaped to clusters {clusters:?} but has grapheme boundaries {graphemes:?}"
        );
    }
}
