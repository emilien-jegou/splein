// Responsibility: Holds a material's steady state to zero builds — the gate a precompiled variant set is judged by.
//
// `roadmap/architecture.md`'s precompiled-materials item says a hitch is worth removing only if the
// steady state is flat: a signature is compiled once, at first use, and never again. That claim is a
// counter, not an eye — `RendererCounters::compositions` counts the material modules a frame
// compiled, which is the moment a new paint shape stalls it.
//
// It lives beside `material_cost.rs` rather than in it because it flips the encode census on, and the
// census is a global: the tests next door are timings, and a counter that adds a branch to every
// encode is the one thing they must not see.

use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneCommand;
use riode_primitives::Fill;

mod common;

use common::{paint_counted, renderer_at, HEIGHT, WIDTH};

/// A `surface` chain of `passes` fills: the composition shape, without a primitive's parameters.
fn paint(passes: usize) -> LayerPaint {
    let chain: Chain = (0..passes).fold(Chain::empty(), |chain, _| {
        chain.with_pass(Fill::solid(0x101014))
    });
    LayerPaint {
        surface: Some(chain),
        ..LayerPaint::default()
    }
}

/// A whole surface painted with `paint`.
fn scene_of(paint: &LayerPaint) -> Scene {
    let mut scene = Scene::new();
    let bounds = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(bounds, Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: bounds,
        extent: bounds,
        paint: paint.clone(),
    });
    scene.push_chunk(chunk);
    scene
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
    );
    damage
}

fn compositions(counters: riode_core::runtime::RendererCounters, frame: &str) -> u64 {
    counters
        .compositions
        .unwrap_or_else(|| panic!("{frame}: the backend reported no material compositions"))
}

#[test]
fn a_signature_builds_once_and_a_warm_frame_builds_nothing() {
    riode_engine_wgpu::set_encode_census_enabled(true);
    let (mut renderer, _gpu) = renderer_at(WIDTH, HEIGHT);
    let damage = full_damage();

    // One signature, three frames. The first frame is the hitch: it has to compile the module.
    let scene = scene_of(&paint(3));
    let cold = compositions(paint_counted(&mut renderer, &scene, &damage), "cold");
    assert!(
        cold > 0,
        "the first frame of a signature builds it — a zero here means the counter is not measuring"
    );
    for frame in ["warm", "warmer"] {
        assert_eq!(
            compositions(paint_counted(&mut renderer, &scene, &damage), frame),
            0,
            "a frame that repeats a signature builds nothing: that is what the cache is for"
        );
    }

    // A second signature pays its own build, and does not disturb the first.
    let other = scene_of(&paint(6));
    assert!(
        compositions(
            paint_counted(&mut renderer, &other, &damage),
            "new signature"
        ) > 0,
        "a distinct signature is a distinct module, so it builds"
    );
    assert_eq!(
        compositions(
            paint_counted(&mut renderer, &other, &damage),
            "new signature, warm"
        ),
        0,
        "and it is cached like the first"
    );
    assert_eq!(
        compositions(paint_counted(&mut renderer, &scene, &damage), "back to the first"),
        0,
        "going back to a settled signature builds nothing either: the map is per signature, not one slot"
    );

    riode_engine_wgpu::set_encode_census_enabled(false);
}
