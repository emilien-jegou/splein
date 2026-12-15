// Responsibility: The offsets a caret may occupy, probed over synthetic cluster tables so a face that
// ligates does not have to exist for the rule to be testable.

//! T04's remaining half was the call site: the policy for *inside* a cluster landed as `cluster_step`,
//! but the leaf still walked the string's graphemes, so a keyboard step could land inside a ligature
//! where the caret has no position. `caret_edges` is what closes that — it takes the clusters the
//! shaper reports and drops the grapheme boundaries they swallowed.
//!
//! Every table here is hand-built, because no face in this repository ligates: the numbers are what a
//! ligating face reports for the same string, which is exactly the disagreement the item is about.

use riode_core::foundation::{Color, IntrinsicSize, Point, Px};
use riode_primitives::text::{
    caret_edges, cluster_step, snap_to_edge, GlyphKey, ShapedGlyph, ShapedLine, TextLayout,
};

/// A layout whose glyph clusters start at the given byte offsets, one glyph each.
fn layout_at(clusters: &[usize]) -> TextLayout {
    let glyphs = clusters
        .iter()
        .enumerate()
        .map(|(i, &cluster)| ShapedGlyph {
            glyph_id: i as u32,
            point: Point::new(i as f32 * 7.0, 0.0),
            advance: 7.0,
            size: 13.0,
            cluster,
            cache_key: GlyphKey(i as u64),
            font_blob: 0,
            color: Color::WHITE,
        })
        .collect();
    let total = clusters.len() as f32 * 7.0;
    TextLayout::new(
        vec![ShapedLine::builder()
            .glyphs(glyphs)
            .width(total)
            .height(16.0)
            .baseline(12.0)
            .font_size(13.0)
            .build()],
        IntrinsicSize::of(Px::from(total), Px::from(16.0)),
    )
}

/// Where a ligating face puts its clusters in `"office"`: `o`, then one glyph for `ffi` spanning bytes
/// 1..4, then `c`, then `e`. A face without `liga` reports every byte.
const OFFICE_LIGATED: [usize; 4] = [0, 1, 4, 5];

#[test]
fn a_ligature_swallows_the_boundaries_inside_it() {
    let layout = layout_at(&OFFICE_LIGATED);
    assert_eq!(
        caret_edges(&layout, "office"),
        vec![0, 1, 4, 5, 6],
        "the two boundaries inside `ffi` are gone; every cluster start and the end remain"
    );
}

/// The point of the whole file: a keyboard step skips the ligature instead of landing inside it.
#[test]
fn stepping_jumps_the_whole_ligature() {
    let edges = caret_edges(&layout_at(&OFFICE_LIGATED), "office");
    assert_eq!(cluster_step(&edges, 0, 1), 1, "o → the ligature's start");
    assert_eq!(cluster_step(&edges, 1, 1), 4, "the ligature → c");
    assert_eq!(
        cluster_step(&edges, 4, -1),
        1,
        "c → the ligature, from the far side"
    );
    assert_eq!(
        cluster_step(&edges, 6, 1),
        6,
        "a step off the end stays put"
    );
}

/// A click or a restored offset can still name a byte inside the ligature — the nearest edge is the
/// answer, and a tie takes the earlier one so the whole cluster reads as one position.
#[test]
fn an_offset_inside_a_cluster_snaps_to_the_nearer_edge() {
    let edges = caret_edges(&layout_at(&OFFICE_LIGATED), "office");
    assert_eq!(
        snap_to_edge(&edges, 2),
        1,
        "'f' is nearer the ligature's start"
    );
    assert_eq!(
        snap_to_edge(&edges, 3),
        4,
        "the second 'f' is nearer its end"
    );
    assert_eq!(snap_to_edge(&edges, 5), 5, "an edge is already an edge");
    assert_eq!(
        snap_to_edge(&edges, 99),
        6,
        "past the end clamps to the end"
    );
}

/// A line break produces no glyph at all, so it is a gap in the shaper's clusters — and both sides of
/// it stay positions. Dropping them would make a Left arrow skip the end of a line.
#[test]
fn a_line_break_is_still_a_position() {
    // "ab\ncd": the newline has no glyph, so the clusters jump from 1 to 3.
    let edges = caret_edges(&layout_at(&[0, 1, 3, 4]), "ab\ncd");
    assert_eq!(edges, vec![0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_face_without_liga_keeps_every_grapheme() {
    let layout = layout_at(&[0, 1, 2, 3, 4, 5]);
    assert_eq!(
        caret_edges(&layout, "office"),
        vec![0, 1, 2, 3, 4, 5, 6],
        "the edges are the walk this was doing before the shaper had a say"
    );
}

#[test]
fn an_unshaped_run_answers_instead_of_panicking() {
    let empty = TextLayout::new(Vec::new(), IntrinsicSize::of(Px::ZERO, Px::ZERO));
    assert_eq!(caret_edges(&empty, ""), vec![0]);
    assert_eq!(caret_edges(&empty, "abc"), vec![0, 1, 2, 3]);
    assert_eq!(snap_to_edge(&[], 7), 7);
}
