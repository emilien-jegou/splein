//! II.3 `reference_equals_optimized`, the general form: the same frame through the optimized path
//! and through the reference arm, pixel for pixel.
//!
//! Reference mode is the arm that makes no claims — native resolution, no retained layer, no
//! replayed chunk, every pass in a group of its own, every frame a full repaint — so a frame that
//! matches it is a frame none of those decisions changed. `reference_mode.rs` covers the damage
//! half; this covers the picture.
//!
//! The mode used to be read from `RIODE_REFERENCE` once per process, which made "both arms in one
//! probe" impossible. `force_reference_mode` is the same override shape `set_damage_overlay`
//! already uses, and it carries the partition rule with it, so one process renders both arms and
//! compares them directly instead of against a golden.

mod common;

use common::{full_damage, paint, pixel, renderer, HEIGHT, WIDTH};
use riode::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::force_reference_mode;
use riode_primitives::{Fill, GroupPhase};
use riode_primitives::Fusion;

/// Halves the accumulated colour; the pair below is order-dependent on purpose.
struct Halve;

const HALVE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    (*payload).color = vec4<f32>((*payload).color.rgb * 0.5, (*payload).color.a);
}
"#;

impl Pass for Halve {
    fn wgsl(&self) -> &'static str {
        HALVE_WGSL
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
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
    fn wgsl(&self) -> &'static str {
        ADD_RED_WGSL
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    fn needs(&self) -> Needs {
        Needs::default()
    }
}

fn scene() -> Scene {
    let mut scene = Scene::new();
    let base = ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let mut chunk = scene.new_chunk(base, Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: base,
        extent: base,
        paint: LayerPaint {
            surface: Some(Fill::solid(0xF0F0F0).into()),
            ..LayerPaint::default()
        },
    });
    let card = ResolvedRect::new(60.0, 40.0, 160.0, 100.0);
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

fn render() -> Vec<u8> {
    // One renderer per arm: the reference arm keeps no retained layer and no compiled chunk, and a
    // shared renderer would let the optimized arm's cache answer for it.
    let (mut painted, mut readback) = renderer();
    paint(&mut painted, &mut readback, &scene(), &full_damage())
}

#[test]
fn the_reference_arm_and_the_optimized_one_draw_the_same_frame() {
    force_reference_mode(false);
    let optimized = render();
    let optimized_groups =
        riode_primitives::group_count(&paint_of_card(), GroupPhase::Composite, Fusion::Fused);

    force_reference_mode(true);
    let reference = render();
    let reference_groups = riode_primitives::group_count(
        &paint_of_card(),
        GroupPhase::Composite,
        Fusion::OnePerPass,
    );

    // Back to the default so anything else in this process sees the ordinary path.
    force_reference_mode(false);

    // Non-vacuity: the two arms really did take different partitions, so equality below is about
    // the picture and not about two identical renders.
    assert_eq!(optimized_groups, 1, "the optimized arm did not fuse the card's two passes");
    assert_eq!(reference_groups, 2, "the reference arm did not materialise both passes");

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
    for chunk in scene.chunks.iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::BeginLayer { paint, .. } = command {
                return paint.clone();
            }
        }
    }
    LayerPaint::default()
}
