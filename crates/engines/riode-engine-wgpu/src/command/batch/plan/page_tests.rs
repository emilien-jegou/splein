// Responsibility: Pins the counterfactual a bindless lane would act on.

use super::test_support::push_glyph_quad_on_page;
use super::*;

#[test]
fn a_page_change_is_counted_as_a_draw_a_lane_would_merge() {
    let mut batch = Batch::new();
    push_glyph_quad_on_page(&mut batch, 0.0, 0.0, None, 0);
    push_glyph_quad_on_page(&mut batch, 100.0, 0.0, None, 1);
    let stats = batch.plan();
    assert_eq!(stats.merged, 0, "two pages merged without a lane");
    assert_eq!(
        stats.texture_blocked, 1,
        "the page was not counted as the blocker"
    );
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
        Some(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(50.0)
                .height(50.0)
                .build(),
        ),
        1,
    );
    let stats = batch.plan();
    assert_eq!(stats.merged, 0);
    assert_eq!(
        stats.texture_blocked, 0,
        "a clip difference was charged to the texture"
    );
}
