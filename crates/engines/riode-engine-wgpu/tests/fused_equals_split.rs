//! II.3 `fused_equals_split`: the image does not depend on the fusion partition.
//!
//! The partitioner closes a group only when a pass needs something the open draw cannot give it, so
//! a chain of two plain passes is one draw. The arm to compare against is not a second
//! implementation but the *same* partitioner forced to its reference rule — one group per pass, so
//! every pass materialises — which is why this measures the partitioner instead of a hand-rolled
//! split.
//!
//! Two traps this file is shaped around. The composition is cached per renderer, so each arm gets
//! its own: a shared cache would answer the second arm with the first arm's module and the probe
//! would pass for nothing. And the fixture's passes are order-dependent on purpose — rendering them
//! in the other order must change pixels — so "identical" is a claim about the partition and not
//! about two passes that happen to commute.

mod common;

use common::{full_damage, paint, pixel, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::compose::{group_count, Fusion, GroupPhase};
use riode_primitives::Fill;

/// Halves the accumulated colour: `0.5 * in`.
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

/// Adds a quarter to red, after [`Halve`]: `0.5 * in + 0.25`. The pair does not commute, which is
/// what makes an order or a dropped pass visible in the output.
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

fn chain(order: &[bool]) -> Chain {
    Chain::from_boxes(
        order
            .iter()
            .map(|halve| {
                if *halve {
                    Box::new(Halve) as Box<dyn Pass>
                } else {
                    Box::new(AddRed)
                }
            })
            .collect(),
    )
}

/// A card painted `colour`, composited through `composite`.
fn card(composite: Chain, colour: u32) -> Scene {
    let mut scene = Scene::new();
    let card = ResolvedRect::builder()
        .x(60.0)
        .y(40.0)
        .width(160.0)
        .height(100.0)
        .build();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(composite),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: card,
        extent: card,
        paint: LayerPaint {
            surface: Some(Fill::solid(colour).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(composite: Chain, reference: bool) -> Vec<u8> {
    // A renderer per arm: the composed module is cached per renderer, and a shared one would hand
    // the second arm the first arm's partition. The arm is stated on the renderer itself, so this
    // process's other renderers — if any — keep their own.
    let (mut painted, mut readback) = renderer();
    painted.set_reference_mode(reference);
    paint(
        &mut painted,
        &mut readback,
        &card(composite, 0x3366CC),
        &full_damage(),
    )
}

fn differing(first: &[u8], second: &[u8]) -> usize {
    let mut differing = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            if pixel(first, x, y) != pixel(second, x, y) {
                differing += 1;
            }
        }
    }
    differing
}

#[test]
fn the_image_does_not_depend_on_the_fusion_partition() {
    let paint_ = LayerPaint {
        composite: Some(chain(&[true, false])),
        ..LayerPaint::default()
    };

    // The fixture has to be able to fail: the same two passes in the other order must not match,
    // or "identical" would be measuring two passes that commute.
    let ordered = render(chain(&[true, false]), false);
    let reversed = render(chain(&[false, true]), false);
    assert!(
        differing(&ordered, &reversed) > 1000,
        "halving then adding is commutative enough that a lost or reordered pass would be \
         invisible: {} px differ",
        differing(&ordered, &reversed)
    );

    // Fused: two passes, one draw.
    let fused_groups = group_count(&paint_, GroupPhase::Composite, Fusion::Fused);
    let fused = render(chain(&[true, false]), false);

    // Split: the same partitioner with every pass materialised.
    let split_groups = group_count(&paint_, GroupPhase::Composite, Fusion::OnePerPass);
    let split = render(chain(&[true, false]), true);

    assert_eq!(fused_groups, 1, "two plain passes did not fuse");
    assert_eq!(
        split_groups, 2,
        "the reference partition did not split them"
    );
    assert_eq!(
        differing(&fused, &split),
        0,
        "the fused frame and the split frame differ: the fusion partition changed the image"
    );
}
