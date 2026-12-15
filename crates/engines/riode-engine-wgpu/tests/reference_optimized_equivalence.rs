//! II.3 `reference_equals_optimized`, the general form: the same frame through the optimized path
//! and through the reference arm, pixel for pixel.
//!
//! Reference mode is the arm that makes no claims — native resolution, no retained layer, no
//! replayed chunk, every pass in a group of its own, every frame a full repaint — so a frame that
//! matches it is a frame none of those decisions changed. `reference_mode.rs` covers the damage
//! half; this covers the picture.
//!
//! The mode used to be read from `RIODE_REFERENCE` once per process, which made "both arms in one
//! probe" impossible — and then a process-wide override was added to paper over it. The arm is a
//! value now ([`RenderOptions`]), so each arm is a context of its own and the probe compares them
//! directly instead of against a golden.

mod common;

use common::{full_damage, paint, pixel, renderer_with, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::compose::Fusion;
use riode_engine_wgpu::compose::GroupPhase;
use riode_engine_wgpu::RenderOptions;
use riode_primitives::Fill;

/// Halves the accumulated colour; the pair below is order-dependent on purpose.
struct Halve;

const HALVE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    (*payload).color = vec4<f32>((*payload).color.rgb * 0.5, (*payload).color.a);
}
"#;

impl Pass for Halve {
    fn body(&self) -> &'static str {
        HALVE_WGSL
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::default()
    }
}

struct AddRed;

const ADD_RED_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    (*payload).color = vec4<f32>((*payload).color.r + 0.25, (*payload).color.g, (*payload).color.b, (*payload).color.a);
}
"#;

impl Pass for AddRed {
    fn body(&self) -> &'static str {
        ADD_RED_WGSL
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::default()
    }
}

fn scene() -> Scene {
    let mut scene = Scene::new();
    let base = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(base, Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: base,
        extent: base,
        paint: LayerPaint {
            surface: Some(Fill::solid(0xF0F0F0).into()),
            ..LayerPaint::default()
        },
    });
    let card = ResolvedRect::builder()
        .x(60.0)
        .y(40.0)
        .width(160.0)
        .height(100.0)
        .build();
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![
                Box::new(Halve) as Box<dyn Pass>,
                Box::new(AddRed),
            ])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: card,
        extent: card,
        paint: LayerPaint {
            surface: Some(Fill::solid(0x3366CC).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(reference: bool) -> Vec<u8> {
    // One renderer per arm: the reference arm keeps no retained layer and no compiled chunk, and a
    // shared renderer would let the optimized arm's cache answer for it.
    let (mut painted, mut readback) = renderer_with(RenderOptions {
        reference,
        ..RenderOptions::default()
    });
    paint(&mut painted, &mut readback, &scene(), &full_damage())
}

#[test]
fn the_reference_arm_and_the_optimized_one_draw_the_same_frame() {
    let optimized = render(false);
    let optimized_groups = riode_engine_wgpu::compose::group_count(
        &paint_of_card(),
        GroupPhase::Composite,
        Fusion::Fused,
    );

    let reference = render(true);
    let reference_groups = riode_engine_wgpu::compose::group_count(
        &paint_of_card(),
        GroupPhase::Composite,
        Fusion::OnePerPass,
    );

    // Non-vacuity: the two arms really did take different partitions, so equality below is about
    // the picture and not about two identical renders.
    assert_eq!(
        optimized_groups, 1,
        "the optimized arm did not fuse the card's two passes"
    );
    assert_eq!(
        reference_groups, 2,
        "the reference arm did not materialise both passes"
    );

    let mut differing = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            if pixel(&optimized, x, y) != pixel(&reference, x, y) {
                differing += 1;
            }
        }
    }
    assert_eq!(
        differing, 0,
        "the reference arm and the optimized one differ in {differing} px: one of the optimized \
         path's decisions (native size, retention, replay, fusion, damage) changed the picture"
    );
}

/// The card's paint, out of the scene the probe actually draws, so the group counts describe that
/// fixture rather than a copy of it.
fn paint_of_card() -> LayerPaint {
    let scene = scene();
    for chunk in scene.iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::BeginLayer { paint, .. } = command {
                return paint.clone();
            }
        }
    }
    LayerPaint::default()
}
