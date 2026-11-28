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

use riode::foundation::{Color, DamageRegion, LayerPaint, Point, ResolvedRect};
use riode::scene::command::SceneCommand;
use riode::scene::scene::Scene;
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

/// One frame of `scene`, with the encode census on, as (ops, draws).
fn measure(scene: &Scene) -> (u64, u64) {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        set_encode_census_enabled(true);
        let mut renderer = WgpuRenderer::new(gpu);
        let readback = ReadbackBuffer::new();
        let counters = renderer
            .render_scene_offscreen_counted(scene, Color::hex(0x000000), &full_damage())
            .expect("render");
        let mut readback = readback;
        let _ = readback.readback_rgba8(&renderer.gpu()).expect("readback");
        (
            counters.scene_ops.unwrap_or_default(),
            counters.draw_calls.unwrap_or_default(),
        )
    })
}

/// A scene's ops and its draws are two different numbers, and the second is the one that matters.
#[test]
fn the_draws_a_frame_issues_are_measured_against_the_ops_it_asked_for() {
    for count in [1usize, 4, 12] {
        let (ops, draws) = measure(&rects(count));
        println!("{count} rects: {ops} ops -> {draws} draws");
        assert_eq!(
            ops, count as u64,
            "{count} rects should be {count} ops, not {ops}"
        );
        assert!(
            draws >= 1 && draws <= ops,
            "{count} rects issued {draws} draws for {ops} ops: a draw that does not correspond \
             to an op means the census is counting something else"
        );
        // The baseline, pinned deliberately: same paint, same chunk, adjacent rects, and the
        // batching merges none of them. That 1:1 ratio is what II.8 has to beat, and this
        // assertion is where the day it does will show up.
        assert_eq!(
            draws, ops,
            "{count} rects cost {draws} draws for {ops} ops: the one-draw-per-op baseline moved, \
             so II.8's number in the roadmap needs re-measuring"
        );
    }

    // One rect is one draw with no ambiguity, so a census that reports anything else is broken
    // rather than merely measuring a different batching decision.
    let (_, single) = measure(&rects(1));
    assert_eq!(single, 1, "a single rect must be a single draw");
}
