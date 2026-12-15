// Responsibility: Tests draw-plan merging and measured draw counts.

use super::*;

#[test]
fn the_planner_merges_what_it_can_and_the_measurement_says_which() {
    // Images: disjoint, same image, same pipeline — one draw, and the plan says so.
    let (ops, draws, merged) = measure_merge(&images(4));
    println!(
        "4 images: {} asked -> {ops} ops, {draws} draws, {merged} merged",
        ops + merged
    );
    assert_eq!(
        ops + merged,
        4,
        "four image draws should be four ops before planning"
    );
    assert_eq!(
        draws, 1,
        "four disjoint draws of one image are one draw after planning, not {draws}"
    );

    // Material draws: same paint, disjoint, and now one draw — through two folds, neither of which
    // is the vertex-range merge: the emitter writes the four boxes onto one op as it emits them, and
    // the instanced lane is what makes one op one draw.
    let (ops, draws, merged) = measure_merge(&rects(4));
    println!("4 material surfaces: {ops} ops -> {draws} draws, {merged} merged");
    assert_eq!(
        merged, 0,
        "no material draw is merged by the vertex-range merge; the lane is what grouped these"
    );
    assert_eq!(ops, 1, "four surfaces of one program planned to {ops} ops");
    assert_eq!(draws, 1, "four surfaces of one program cost {draws} draws");
}

/// What a bindless lane would buy, in draws, on the one scene where it can pay.
///
/// Eight images with eight distinct textures and nothing else in common. The plan merges none of
/// them — `op_key` hashes the image bind, because a draw carries one texture — and
/// `texture_blocked` is the counterfactual beside that: seven of the eight draws exist only
/// because the texture is a bind. This is the number II.20.1's bindless proposal is judged on, and
/// it is measured before the feature and limits it needs are built.
#[test]
fn distinct_textures_are_the_only_thing_keeping_these_draws_apart() {
    const COUNT: usize = 8;
    let scene = distinct_images(COUNT);
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        set_encode_census_enabled(true);
        let mut renderer = WgpuRenderer::new(gpu);
        let counters = renderer
            .render_scene_offscreen_counted(&scene, Color::hex(0x000000), &full_damage())
            .expect("render");
        let census = renderer.last_encode_census().expect("census");
        let draws = counters.draw_calls.unwrap_or_default();
        println!(
            "{COUNT} distinct images: {draws} draws, {} merged, {} a lane would merge",
            census.merged, census.texture_blocked
        );
        assert_eq!(census.merged, 0, "distinct textures merged without a lane");
        assert_eq!(
            census.texture_blocked,
            (COUNT - 1) as u32,
            "a lane would have collapsed {COUNT} image draws into one, and the plan counted {}",
            census.texture_blocked
        );
    });
}
