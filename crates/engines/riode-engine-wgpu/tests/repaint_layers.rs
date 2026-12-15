// Responsibility: Guards layer targets against re-compositing stale content.

mod common;

use common::{assert_stable, full_damage, paint, paint_counted, renderer};
use riode_core::foundation::{Chain, Color, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::{effects::Opacity, Fill};

fn layer() -> ResolvedRect {
    ResolvedRect::builder()
        .x(80.0)
        .y(50.0)
        .width(120.0)
        .height(80.0)
        .build()
}

/// One chunk carrying the scene's layer so every frame re-emits it.
fn scene_with(paint: LayerPaint, content: LayerPaint) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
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
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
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
        assert_stable(
            &previous,
            &current,
            None,
            &format!("opacity layer frame {frame}"),
        );
        previous = current;
    }
}

/// Two isolated cards, far apart, in one chunk — the layout a repaint has to narrow.
fn two_cards() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
        Point::ZERO,
    );
    for (index, rect) in [
        ResolvedRect::builder()
            .x(10.0)
            .y(10.0)
            .width(60.0)
            .height(40.0)
            .build(),
        ResolvedRect::builder()
            .x(200.0)
            .y(110.0)
            .width(80.0)
            .height(60.0)
            .build(),
    ]
    .into_iter()
    .enumerate()
    {
        let id = LayerId(index as u64 + 1);
        chunk.push(SceneCommand::BeginLayer {
            id,
            rect,
            extent: rect,
            paint: LayerPaint {
                composite: Some(Chain::from(Opacity::new(0.6))),
                ..LayerPaint::default()
            },
        });
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: translucent_content(),
        });
        chunk.push(SceneCommand::EndLayer { id });
    }
    scene.push_chunk(chunk);
    scene
}

/// A repainted chunk executes every layer that can touch the region it repaints.
///
/// It used to be the layer: the chunk was the *selection* unit, replayed once per damage clip, and
/// a layer whose paint box missed that clip was skipped outright so it did not pay its clear, its
/// capture and its composite for a composite that could not land a sample.
///
/// That was wrong while the repaint was unclipped, and it is right while it is clipped. A layer's
/// body writes a content target that is cleared whole and handed to the composite, and the
/// composite reads that target at a *distance* from the fragment it writes — so clipping a body and
/// culling a layer are different operations. A cull says "this layer paints nothing inside the
/// region being repainted", which is exact once the region is a scissor: the clip is not slicing an
/// intermediate the composite reads, it is the boundary of what the frame writes at all (see
/// `layer_body_complete.rs` for the case where it *would* slice one).
///
/// So the pin is two-sided: a frame that repaints the whole box culls nothing, a frame with a narrow
/// damage rect culls the layers that cannot reach it — and both produce the full frame, pixel for
/// pixel. That second half is R24's saving, measured where the saving has to be proved rather than
/// claimed.
#[test]
fn a_repainted_chunk_executes_every_layer_in_it() {
    riode_engine_wgpu::set_encode_census_enabled(true);
    let scene = two_cards();
    let (mut renderer, mut readback) = renderer();
    let reference = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_eq!(
        renderer.last_encode_census().expect("census").culled_layers,
        0,
        "a full frame skipped a layer nothing clipped"
    );

    let mut one = DamageRegion::new();
    one.push(
        ResolvedRect::builder()
            .x(10.0)
            .y(10.0)
            .width(60.0)
            .height(40.0)
            .build(),
    );
    let partial = paint(&mut renderer, &mut readback, &scene, &one);
    let census = renderer.last_encode_census().expect("census");
    // Either door counts. A layer that a *fold* removed has nothing left to cull, so the same saving
    // arrives as culled draws instead: `command/batch/composite.rs` drops a layer that only
    // multiplies disjoint content, and what it leaves behind is bounded by the same clip.
    let culled = census.culled_layers + census.culled;
    assert!(
        culled > 0,
        "a narrow damage rect repainted both cards of a two-card chunk: the repaint is still \
         bounded by the chunk rather than by the damage"
    );
    let differing = reference
        .as_chunks::<4>()
        .0
        .iter()
        .zip(partial.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        differing, 0,
        "a partial frame of a two-card chunk changed {differing} px against a full redraw"
    );
}

/// A damage-only frame on a layer-bearing chunk replays it; it does not re-lower it.
///
/// This is what a cache key that carries the repaint clip costs: the same content, untouched, is
/// lowered again for every clip the damage produces — the layer path used to take that per-clip
/// route because its ops were emitted with the clip already baked in. A clip-free stream plus
/// `clip_op` at replay makes the two frames one cache entry, and the second frame a hit.
#[test]
fn a_damage_only_frame_replays_a_layer_chunk_instead_of_re_lowering_it() {
    let scene = scene_with(LayerPaint::default(), translucent_content());
    let (mut renderer, _readback) = renderer();

    let first = paint_counted(&mut renderer, &scene, &full_damage());
    assert_eq!(
        first.chunk_cache_misses,
        Some(1),
        "the first frame lowers the chunk"
    );

    // A repaint clip inside the layer's box: the chunk is damage-selected and its content is
    // unchanged, so there is nothing to lower.
    let mut one = DamageRegion::new();
    one.push(
        ResolvedRect::builder()
            .x(90.0)
            .y(60.0)
            .width(40.0)
            .height(20.0)
            .build(),
    );
    let second = paint_counted(&mut renderer, &scene, &one);
    assert_eq!(
        second.chunk_cache_misses,
        Some(0),
        "an unchanged chunk was re-lowered under a repaint clip"
    );
    // A replay looks the entry up twice (the selection and the replay itself), so the count is not
    // the number of clips — what matters is that the frame drew from the cache at all.
    assert!(
        second.chunk_cache_hits.unwrap_or(0) >= 1,
        "the chunk replayed from the cache instead"
    );
}
