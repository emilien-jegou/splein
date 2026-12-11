// Responsibility: Measures the draws a frame issues against the ops a scene asked for.

//! II.8's rule is *measure the merge before building it*, and the number that decides the work is
//! the gap between what the scene author wrote and what the encoder submitted. A scene of three
//! fills is three ops; if it is also three draws, the batching is not merging anything and
//! instancing has something to win; if it is one draw, the merge already happened and the win is
//! elsewhere.
//!
//! This probe prints both numbers for a handful of shapes so the decision rests on the measurement
//! rather than on a reading of `Batch::plan`. The assertions pin the *relationship* — draws never
//! exceed ops, and a scene of one rect is one draw — not a budget: a number that moves when the
//! batching changes is the point.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::image::ImageSource;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer, set_encode_census_enabled};
use riode_primitives::Fill;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 96;

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32));
    damage
}

/// `count` solid rects, all in one chunk, all the same paint.
fn rects(count: usize) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    for index in 0..count {
        // All inside the surface: a rect that falls off it is culled, and a cull is not a merge.
        let x = 4.0 + (index as f32) * 12.0;
        let rect = ResolvedRect::new(x, 8.0, 10.0, 10.0);
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: LayerPaint {
                surface: Some(Fill::solid(0xFF8C00).into()),
                ..LayerPaint::default()
            },
        });
    }
    scene.push_chunk(chunk);
    scene
}

/// `count` image draws of the *same* image, pairwise disjoint: the kind the planner may merge.
fn images(count: usize) -> Scene {
    let pixels = [200u8, 40, 40, 255].repeat(4 * 4);
    let image = ImageSource::from_rgba8(4, 4, pixels);
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    for index in 0..count {
        let rect = ResolvedRect::new(4.0 + (index as f32) * 12.0, 8.0, 10.0, 10.0);
        chunk.push(SceneCommand::DrawImage {
            rect,
            image: image.clone(),
            tint: Color::WHITE,
            cut: None,
        });
    }
    scene.push_chunk(chunk);
    scene
}

/// A frame's (ops, draws, merged), from the plan and the census.
fn measure_merge(scene: &Scene) -> (u64, u64, u64) {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        set_encode_census_enabled(true);
        let mut renderer = WgpuRenderer::new(gpu);
        let counters = renderer
            .render_scene_offscreen_counted(scene, Color::hex(0x000000), &full_damage())
            .expect("render");
        (
            counters.scene_ops.unwrap_or_default(),
            counters.draw_calls.unwrap_or_default(),
            counters.merged_draws.unwrap_or_default(),
        )
    })
}

/// `count` image draws, each a *distinct* image, so the planner has nothing to merge.
///
/// A repaint cull is per op, and a merged op covers the union of its members: eight draws of one
/// image become one op whose bounds span all eight, which cannot be culled by any narrower clip.
/// The kind that stays 1:1 is the kind that can measure the cull.
fn distinct_images(count: usize) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    for index in 0..count {
        let shade = (40 + index * 20) as u8;
        let image = ImageSource::from_rgba8(4, 4, [shade, 60, 120, 255].repeat(4 * 4));
        chunk.push(SceneCommand::DrawImage {
            rect: ResolvedRect::new(4.0 + (index as f32) * 12.0, 8.0, 10.0, 10.0),
            image,
            tint: Color::WHITE,
            cut: None,
        });
    }
    scene.push_chunk(chunk);
    scene
}

/// A repaint issues only the draws its clip can reach, and the frame comes out identical.
///
/// The clip a repainted chunk replays under is `chunk ∩ damage`: it narrowed the *pixels* but not
/// the work, so every op the chunk held was issued and the rasterizer rejected the ones outside.
/// This pins both halves — the excluded draws are not issued, and the frame they no longer draw is
/// the same frame, pixel for pixel, which is the only reason the skip is allowed.
#[test]
fn a_repaint_issues_only_the_draws_its_clip_can_reach() {
    const COUNT: usize = 8;
    let scene = distinct_images(COUNT);
    let mut damage = DamageRegion::new();
    // Exactly the first image's box: one op reaches the clip, the rest fall outside it.
    damage.push(ResolvedRect::new(4.0, 8.0, 10.0, 10.0));

    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        set_encode_census_enabled(true);
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        let whole = renderer
            .render_scene_offscreen_counted(&scene, Color::hex(0x000000), &full_damage())
            .expect("full frame");
        let reference = readback
            .readback_rgba8(renderer.gpu())
            .expect("readback");

        // Same scene, second frame, one image damaged: the chunk is cached, so it replays under
        // the damage clip instead of being re-emitted.
        let partial = renderer
            .render_scene_offscreen_counted(&scene, Color::hex(0x000000), &damage)
            .expect("partial frame");
        let repainted = readback
            .readback_rgba8(renderer.gpu())
            .expect("readback");

        let whole_draws = whole.draw_calls.unwrap_or_default();
        let partial_draws = partial.draw_calls.unwrap_or_default();
        let culled = partial.culled_draws.unwrap_or_default();
        let passes = whole.passes.unwrap_or_default();
        println!(
            "{COUNT} distinct images: full frame {whole_draws} draws in {passes} passes; \
             one-image repaint {partial_draws} draws, {culled} culled"
        );
        assert!(
            passes >= 1,
            "the census reports no passes: the second denominator II.8 needs is not wired"
        );

        assert_eq!(
            culled,
            (COUNT - 1) as u64,
            "one op reaches the damaged box, so {} of the {COUNT} image ops must be culled",
            COUNT - 1
        );
        assert!(
            partial_draws < whole_draws,
            "the repaint issued {partial_draws} draws against the full frame's {whole_draws} with \
             {culled} ops culled: the skip did not reach the encoder"
        );
        let differing = count_differing(&reference, &repainted);
        assert_eq!(
            differing, 0,
            "the repaint skipped {culled} draws and changed {differing} px: a draw whose bounds \
             miss its own clip is not allowed to be visible"
        );
    });
}

/// How many pixels two RGBA8 frames disagree on.
fn count_differing(first: &[u8], second: &[u8]) -> usize {
    first
        .as_chunks::<4>().0.iter()
        .zip(second.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}

/// A scene's ops and its draws are two different numbers, and the second is the one that matters.
///
/// `scene_ops` is read after planning, so what the scene *asked for* is `scene_ops + merged`: the
/// plan only ever removes ops. Both halves are asserted, because a merge that silently dropped an
/// op would otherwise look like a merge.
#[test]
fn the_draws_a_frame_issues_are_measured_against_the_ops_it_asked_for() {
    for count in [1usize, 4, 12] {
        let (ops, draws, merged) = measure_merge(&rects(count));
        let asked = ops + merged;
        println!("{count} rects: {asked} asked -> {ops} ops, {draws} draws, {merged} merged");
        assert_eq!(
            asked, count as u64,
            "{count} rects should be {count} ops before planning, not {asked}"
        );
        assert!(
            draws >= 1 && draws <= asked,
            "{count} rects issued {draws} draws for {asked} ops: a draw that does not correspond \
             to an op means the census is counting something else"
        );
        // The baseline, pinned deliberately: a material draw streams its own uniforms, so the
        // batching cannot merge it and the ratio stays 1:1. That is the number II.8 has to beat,
        // and this assertion is where the day instancing lands will show up.
        assert_eq!(
            draws,
            asked,
            "{count} rects cost {draws} draws for {asked} ops: the one-draw-per-material-op \
             baseline moved, so II.8's number in the roadmap needs re-measuring"
        );
    }
}

/// The batching does merge — just not everything, and the difference is the measurement.
///
/// `Batch::plan` merges base quads, glyph runs and image draws whose bounds are pairwise
/// disjoint; it does not merge a material draw, because each one streams its own element
/// uniforms, so two draws cannot become one without instancing. A single draw count cannot
/// distinguish "no batching" from "batching that cannot reach this kind", and a frame of cards is
/// entirely the second case — which is the whole reason II.8 exists.
#[test]
fn the_planner_merges_what_it_can_and_the_measurement_says_which() {
    // Images: disjoint, same image, same pipeline — one draw, and the plan says so.
    let (ops, draws, merged) = measure_merge(&images(4));
    println!("4 images: {} asked -> {ops} ops, {draws} draws, {merged} merged", ops + merged);
    assert_eq!(
        ops + merged,
        4,
        "four image draws should be four ops before planning"
    );
    assert_eq!(
        draws, 1,
        "four disjoint draws of one image are one draw after planning, not {draws}"
    );

    // Material draws: same paint, disjoint, and still one draw each.
    let (ops, draws, merged) = measure_merge(&rects(4));
    println!("4 material surfaces: {ops} ops -> {draws} draws, {merged} merged");
    assert_eq!(merged, 0, "no material draw may be merged without instancing");
    assert_eq!(ops, 4, "four surfaces should be four ops");
    assert_eq!(
        draws, 4,
        "four material draws must stay four: each streams its own uniforms, and a merge there is \
         instancing, which is not built"
    );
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
