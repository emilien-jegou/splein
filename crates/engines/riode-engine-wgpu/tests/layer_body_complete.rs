// Responsibility: A layer's body writes an intermediate, so the damage scissor must not bound it.

//! The content target of a layer is cleared to transparent over its whole extent and painted by the
//! layer's own body. Its reader is the composite, which samples *content*, and a composite is
//! allowed to sample content at a distance from the fragment it writes — a lens displaces its
//! sample, a frost kernel taps its neighbours, a rim band compresses the surroundings into a strip.
//!
//! Clipping the body to the damage sliver therefore paints a *partial* intermediate and hands it to
//! a reader that asks for more than the sliver. The visible result is a band of the element that
//! reads transparent texels, and the band moves with the damage: exactly what a card "cropped at the
//! bottom" looks like while the pointer moves over it.
//!
//! `damage_content_reach.rs` covers the declared case, where a pass states how far it reads and the
//! dependency walk widens the repaint. This file covers the case that made that declaration
//! load-bearing: the same read with no reach stated. Correctness must not depend on a pass
//! remembering a number — a layer is an intermediate, and an intermediate is written whole.

mod common;

use common::{paint, renderer as fresh, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The card, in logical px.
const CARD: (f32, f32, f32, f32) = (100.0, 60.0, 120.0, 80.0);
/// How far below each fragment the composite reads its own content.
const LOOK_DOWN: f32 = 8.0;

/// Content, sampled [`LOOK_DOWN`] px *below* each fragment, and declared as sampling nothing.
///
/// The declaration is the point: `reach` is left at its default, so the dependency walk sees a layer
/// that reads only what it writes. A partial repaint then clips the body and the last rows inside
/// the clip read the transparent texels underneath it.
struct LookDown;

const CONTENT_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let size = vec2<f32>(textureDimensions(content_tex, 0));
    let uv = (*payload).uv + vec2<f32>(0.0, 8.0) / size;
    (*payload).color = textureSampleLevel(content_tex, pass_sampler, uv, 0.0);
}
"#;

impl Pass for LookDown {
    fn body(&self) -> &'static str {
        CONTENT_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs {
            content: true,
            backdrop: None,
            isolate: false,
        }
    }
}

fn card() -> ResolvedRect {
    ResolvedRect::builder()
        .x(CARD.0)
        .y(CARD.1)
        .width(CARD.2)
        .height(CARD.3)
        .build()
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

/// One isolated card whose composite reads its own content downward, over a flat page.
fn content_scene() -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0xFFFFFF));
    scene.push_chunk(base);

    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card(),
        extent: card(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(LookDown)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card(), 0x000000));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// Damage covering the card's top half. The layer body is a fraction of the frame, so the frame
/// repaints it under a scissor — and the composite then reads content below that scissor.
#[test]
fn an_undeclared_content_reader_still_gets_its_whole_box() {
    let (mut renderer, mut readback) = fresh();
    paint(
        &mut renderer,
        &mut readback,
        &content_scene(),
        &full_damage(),
    );

    let mut top_half = DamageRegion::new();
    top_half.push(
        ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3 / 2.0)
            .build(),
    );
    let partial = paint(&mut renderer, &mut readback, &content_scene(), &top_half);

    let (mut reference, mut reference_readback) = fresh();
    let full = paint(
        &mut reference,
        &mut reference_readback,
        &content_scene(),
        &full_damage(),
    );

    let mut differing = 0usize;
    let mut worst = (0i32, 0usize, 0usize);
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            let at = (y * WIDTH as usize + x) * 4;
            if partial[at..at + 4] != full[at..at + 4] {
                differing += 1;
                let delta = (0..4)
                    .map(|i| (full[at + i] as i32 - partial[at + i] as i32).abs())
                    .max()
                    .unwrap_or(0);
                if delta > worst.0 {
                    worst = (delta, x, y);
                }
            }
        }
    }
    assert!(
        differing == 0,
        "{differing} px differ from a full redraw; worst at ({}, {}) differs by {} codes. The card \
         reads its content {LOOK_DOWN} px below each fragment, so the rows just inside the clip read \
         texels the clipped body left transparent. A layer body writes an intermediate, and an \
         intermediate is written whole no matter what its pass declares",
        worst.1,
        worst.2,
        worst.0
    );
}
