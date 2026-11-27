// Responsibility: Guards layer targets against re-compositing stale content.

mod common;

use common::{assert_stable, full_damage, paint, renderer};
use riode::foundation::{Chain, Color, DamageRegion, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_primitives::{effects::Opacity, Fill};

fn layer() -> ResolvedRect {
    ResolvedRect::new(80.0, 50.0, 120.0, 80.0)
}

/// One chunk carrying the scene's layer so every frame re-emits it.
fn scene_with(paint: LayerPaint, content: LayerPaint) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, 320.0, 200.0),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        paint,
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: layer(),
        extent: layer(),
        paint: content,
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn translucent_content() -> LayerPaint {
    LayerPaint {
        surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.5)).into()),
        ..LayerPaint::default()
    }
}

fn assert_two_paints_stable(scene: &Scene, what: &str) {
    let (mut renderer, mut readback) = renderer();
    let first = paint(&mut renderer, &mut readback, scene, &full_damage());
    let second = paint(&mut renderer, &mut readback, scene, &full_damage());
    assert_stable(&first, &second, None, what);
}

#[test]
fn faded_layer_repaint_is_stable() {
    let scene = scene_with(
        LayerPaint {
            composite: Some(Chain::from(Opacity::new(0.5))),
            ..LayerPaint::default()
        },
        translucent_content(),
    );
    assert_two_paints_stable(&scene, "opacity layer");
}

/// Chain that passes its layer content through unchanged, so any alpha the
/// content target accumulates shows up in the composite.
struct PassThrough;

impl Pass for PassThrough {
    fn wgsl(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &riode::foundation::Geo, _buffer: &mut [u8]) {}
}

#[test]
fn effect_layer_repaint_is_stable() {
    let scene = scene_with(
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(PassThrough)])),
            ..LayerPaint::default()
        },
        translucent_content(),
    );
    assert_two_paints_stable(&scene, "effect layer");
}

/// Backdrop-reading effect. Its layer target used to be the one target the
/// pass skipped clearing, so every frame blended over the previous frame's
/// content: translucent text darkened and a backdrop-reading layer turned opaque.
struct BackdropPassThrough;

impl Pass for BackdropPassThrough {
    fn wgsl(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &riode::foundation::Geo, _buffer: &mut [u8]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
}

#[test]
fn backdrop_layer_repaint_is_stable() {
    let scene = scene_with(
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(BackdropPassThrough)])),
            ..LayerPaint::default()
        },
        translucent_content(),
    );
    assert_two_paints_stable(&scene, "backdrop layer");
}

/// Partial frames repaint only the damage, so the layer target has to start
/// empty for the clipped composite to stay a single application of its alpha.
#[test]
fn faded_layer_partial_repaints_are_stable() {
    let scene = scene_with(
        LayerPaint {
            composite: Some(Chain::from(Opacity::new(0.5))),
            ..LayerPaint::default()
        },
        translucent_content(),
    );
    let (mut renderer, mut readback) = renderer();
    let mut previous = paint(&mut renderer, &mut readback, &scene, &full_damage());
    let mut damage = DamageRegion::new();
    damage.push(layer());
    for frame in 2..=4 {
        let current = paint(&mut renderer, &mut readback, &scene, &damage);
        assert_stable(&previous, &current, None, &format!("opacity layer frame {frame}"));
        previous = current;
    }
}
