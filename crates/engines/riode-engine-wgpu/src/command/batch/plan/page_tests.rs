// Responsibility: Pins the counterfactual a bindless lane would act on.

use super::*;
use super::tests::glyph;

fn push_glyph_quad_on_page(
    batch: &mut Batch,
    x: f32,
    y: f32,
    scissor: Option<ResolvedRect>,
    page: u16,
) {
    let start = batch.glyph_verts.len() as u32;
    for [dx, dy] in [
        [0.0, 0.0],
        [10.0, 0.0],
        [0.0, 10.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
    ] {
        batch.glyph_verts.push(glyph([x + dx, y + dy]));
    }
    batch.ops.push(Op::Glyphs {
        start,
        count: 6,
        scissor,
        linear: true,
        page,
    });
}

/// The atlas page is the only thing keeping two runs apart, and the plan says so.
///
/// This is the number bindless is judged on: `op_key` hashes `page`, so two runs of text on
/// different pages cannot join however alike they are. `texture_blocked` counts exactly the draws
/// a lane would merge, and a page change that nothing else separates must leave `merged` at zero —
/// otherwise the counter would be reading ordinary batching.
#[test]
fn a_page_change_is_counted_as_a_draw_a_lane_would_merge() {
    let mut batch = Batch::new();
    push_glyph_quad_on_page(&mut batch, 0.0, 0.0, None, 0);
    push_glyph_quad_on_page(&mut batch, 100.0, 0.0, None, 1);
    let stats = batch.plan();
    assert_eq!(stats.merged, 0, "two pages merged without a lane");
    assert_eq!(stats.texture_blocked, 1, "the page was not counted as the blocker");
    assert_eq!(stats.draws_after, 2);

    // Same page: the ordinary merge, and nothing counted as blocked.
    let mut batch = Batch::new();
    push_glyph_quad_on_page(&mut batch, 0.0, 0.0, None, 0);
    push_glyph_quad_on_page(&mut batch, 100.0, 0.0, None, 0);
    let stats = batch.plan();
    assert_eq!(stats.merged, 1);
    assert_eq!(stats.texture_blocked, 0);
    assert_eq!(stats.draws_after, 1);

    // A different clip is not a texture problem: neither merged nor counted.
    let mut batch = Batch::new();
    push_glyph_quad_on_page(&mut batch, 0.0, 0.0, None, 0);
    push_glyph_quad_on_page(
        &mut batch,
        100.0,
        0.0,
        Some(ResolvedRect::new(0.0, 0.0, 50.0, 50.0)),
        1,
    );
    let stats = batch.plan();
    assert_eq!(stats.merged, 0);
    assert_eq!(
        stats.texture_blocked, 0,
        "a clip difference was charged to the texture"
    );
}
