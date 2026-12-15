// Responsibility: Guards the erased area against lagging the repainted area.

mod common;

use common::{assert_stable, full_damage, paint, renderer};
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::{effects::Opacity, Fill};

/// Chain that passes its layer content through unchanged.
struct PassThrough;

impl Pass for PassThrough {
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
}

fn solid(rect: ResolvedRect, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    }
}

fn tile_chunk(scene: &mut Scene) {
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(120.0)
            .y(80.0)
            .width(120.0)
            .height(60.0)
            .build(),
        Point::ZERO,
    );
    for (index, paint) in [
        // A backdrop reader forces the whole chunk to be replayed unclipped.
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(PassThrough)])),
            ..LayerPaint::default()
        },
        LayerPaint {
            composite: Some(Chain::from(Opacity::new(0.5))),
            ..LayerPaint::default()
        },
    ]
    .into_iter()
    .enumerate()
    {
        let rect = ResolvedRect::builder()
            .x(120.0 + index as f32 * 60.0)
            .y(80.0)
            .width(60.0)
            .height(60.0)
            .build();
        chunk.push(SceneCommand::BeginLayer {
            id: LayerId(index as u64 + 1),
            rect,
            extent: rect,
            paint,
        });
        chunk.push(solid(
            ResolvedRect::builder()
                .x(rect.x + 10.0)
                .y(rect.y + 10.0)
                .width(30.0)
                .height(12.0)
                .build(),
            0x1A1D29,
        ));
        chunk.push(SceneCommand::EndLayer {
            id: LayerId(index as u64 + 1),
        });
    }
    scene.push_chunk(chunk);
}

/// Base and tiles in separate chunks, like the demo: the tile chunk is the one
/// whose effects composite over the base.
fn scene_with_backdrop_layer_and_opacity() -> Scene {
    let mut scene = Scene::new();
    let mut base = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
        Point::ZERO,
    );
    base.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
        0xFFFFFF,
    ));
    scene.push_chunk(base);
    tile_chunk(&mut scene);
    scene
}

/// A chunk replayed from the compile cache (`fresh = false`) still repaints:
/// its effect layers composite over whatever the surface holds, so the frame
/// must erase their bounds — otherwise every frame re-blends them.
#[test]
fn cached_chunk_with_a_backdrop_layer_repaints_stably() {
    let (mut renderer, mut readback) = renderer();
    let mut scene = scene_with_backdrop_layer_and_opacity();
    let mut previous = paint(&mut renderer, &mut readback, &scene, &full_damage());

    scene.chunk_mut(1).expect("a second chunk").fresh = false;
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(126.0)
            .y(86.0)
            .width(8.0)
            .height(8.0)
            .build(),
    );
    for frame in 2..=4 {
        let current = paint(&mut renderer, &mut readback, &scene, &damage);
        assert_stable(
            &previous,
            &current,
            None,
            &format!("cached chunk frame {frame}"),
        );
        previous = current;
    }
}

const ORB: f32 = 12.0;

fn orb_damage(from: (f32, f32), to: (f32, f32)) -> DamageRegion {
    let mut damage = DamageRegion::new();
    let x = from.0.min(to.0);
    let y = from.1.min(to.1);
    damage.push(
        ResolvedRect::builder()
            .x(x)
            .y(y)
            .width(ORB + from.0.max(to.0) - x)
            .height(ORB + from.1.max(to.1) - y)
            .build(),
    );
    damage
}

/// Demo shape: a moving element over an effect tile inside one chunk. The
/// chunk replays clipped to the element's damage, so the tile must keep the
/// pixels it already composited.
#[test]
fn orb_motion_over_effect_tile_keeps_the_tile_stable() {
    let (mut renderer, mut readback) = renderer();
    let mut at = (150.0, 55.0);
    let scene = |x: f32, y: f32| {
        let mut scene = scene_with_backdrop_layer_and_opacity();
        scene.chunk_mut(0).expect("a chunk to paint").push(solid(
            ResolvedRect::builder()
                .x(x)
                .y(y)
                .width(ORB)
                .height(ORB)
                .build(),
            0xFF8C00,
        ));
        scene
    };
    let mut previous = paint(
        &mut renderer,
        &mut readback,
        &scene(at.0, at.1),
        &full_damage(),
    );
    for step in 0..3 {
        let next = (at.0 + 4.0, at.1);
        let damage = orb_damage(at, next);
        let current = paint(
            &mut renderer,
            &mut readback,
            &scene(next.0, next.1),
            &damage,
        );
        assert_stable(
            &previous,
            &current,
            Some(damage.bounding_box()),
            &format!("orb step {step}"),
        );
        previous = current;
        at = next;
    }
}
