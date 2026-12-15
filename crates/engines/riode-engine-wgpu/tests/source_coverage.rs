//! The check that no pass read an intermediate texture outside what the frame painted into it.
//!
//! This is the instrument the damage regression lacked. Two arms of the same audit, on the same
//! frame: `intermediate_px` must be zero, and `frame_px` must be non-zero on a partial frame —
//! otherwise the audit is not looking at anything and its zero means nothing.
//!
//! The scene holds all three dependency kinds `Pass::reach` can declare:
//!
//! - a **root backdrop** card, which samples the frame target and may legally read last frame's
//!   pixels outside the repaint region;
//! - a **nested backdrop** card, inside another layer, whose source is an intermediate that is
//!   cleared to transparent before it is painted — reading past the paint is a defect;
//! - a **content** card, which samples its own content target at a distance, also an intermediate.
//!
//! Under the shipped rule a chunk holding any of them is rebuilt whole *and* rasterized without a
//! scissor, so the defect count is zero by construction. That redundancy is why this is a ratchet
//! rather than a bug hunt: either mechanism alone keeps the intermediates covered, and it took
//! removing both — the widening and the clip-free replay — to make the audit fire (7600 px², naming
//! the nested card's box first). That removed state is exactly what shipped two slices ago and broke
//! every demo, so the check has been shown to see the fault it exists for.

mod common;

use common::{paint, renderer as fresh, HEIGHT, WIDTH};
use riode_core::foundation::{
    Chain, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// How far each sampling pass reads from its own fragment.
const REACH: f32 = 12.0;
/// The outer card, in logical px.
const OUTER: (f32, f32, f32, f32) = (40.0, 30.0, 240.0, 100.0);
/// The nested card, well inside the outer one so its footprint stays inside the parent's box.
const INNER: (f32, f32, f32, f32) = (90.0, 50.0, 100.0, 40.0);
/// The content card, beside the outer one.
const CONTENT: (f32, f32, f32, f32) = (40.0, 150.0, 120.0, 30.0);

const SAMPLING_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(12.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

const CONTENT_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let size = vec2<f32>(textureDimensions(content_tex, 0));
    let uv = (*payload).uv + vec2<f32>(12.0, 0.0) / size;
    (*payload).color = textureSampleLevel(content_tex, pass_sampler, uv, 0.0);
}
"#;

/// Samples the parent capture, and says so.
struct BackdropReader;

impl Pass for BackdropReader {
    fn body(&self) -> &'static str {
        SAMPLING_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(REACH))
    }
}

/// Samples its own content, and says so.
struct ContentReader;

impl Pass for ContentReader {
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

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(REACH))
    }
}

fn rect(box_: (f32, f32, f32, f32)) -> ResolvedRect {
    ResolvedRect::builder()
        .x(box_.0)
        .y(box_.1)
        .width(box_.2)
        .height(box_.3)
        .build()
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

/// A card whose composite samples its own content at a distance, as a sibling of the others.
fn content_card() -> SceneCommand {
    SceneCommand::BeginLayer {
        id: LayerId(3),
        rect: rect(CONTENT),
        extent: rect(CONTENT),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(ContentReader)])),
            ..LayerPaint::default()
        },
    }
}

fn scene() -> Scene {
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

    // A chunk is a compile-time batching unit, so its bounds are the draw boxes it holds -- not the
    // viewport, and not the region its passes *read*. That difference is what makes the frame-target
    // number observable below: a card's sampling reach crosses its chunk's edge by design.
    let body = rect(OUTER).union(&rect(CONTENT));
    let mut chunk = scene.new_chunk(body, Point::ZERO);
    // Root backdrop reader.
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: rect(OUTER),
        extent: rect(OUTER),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(BackdropReader)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(rect(OUTER), 0x102030));
    // Nested backdrop reader, inside the root one: its source is an intermediate.
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(2),
        rect: rect(INNER),
        extent: rect(INNER),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(BackdropReader)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(rect(INNER), 0x405060));
    chunk.push(SceneCommand::EndLayer { id: LayerId(2) });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    // Content reader, outside the others.
    chunk.push(content_card());
    chunk.push(solid(rect(CONTENT), 0x708090));
    chunk.push(SceneCommand::EndLayer { id: LayerId(3) });
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

#[test]
fn a_full_frame_leaves_nothing_uncovered() {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &scene(), &full_damage());
    let coverage = renderer.last_coverage();
    assert_eq!(
        coverage.intermediate_px, 0.0,
        "a full frame paints every intermediate over its whole footprint; {coverage:?}"
    );
    assert_eq!(
        coverage.frame_px, 0.0,
        "a full frame paints the frame target everywhere an effect reads; {coverage:?}"
    );
}

/// The ratchet: on a partial frame the intermediates must stay covered, and the frame-target number
/// must be non-zero — otherwise this audit sees nothing and its zero proves nothing.
#[test]
fn a_partial_frame_never_leaves_an_intermediate_uncovered() {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &scene(), &full_damage());

    let mut partial = DamageRegion::new();
    partial.push(
        ResolvedRect::builder()
            .x(OUTER.0)
            .y(OUTER.1)
            .width(40.0)
            .height(30.0)
            .build(),
    );
    paint(&mut renderer, &mut readback, &scene(), &partial);

    let coverage = renderer.last_coverage();
    assert_eq!(
        coverage.intermediate_px, 0.0,
        "a pass sampled an intermediate outside the region painted into it: it read transparent \
         where it wanted content, and the frame is wrong on screen. Footprint {:?}",
        coverage.first_defect
    );
    assert!(
        coverage.frame_px > 0.0,
        "no pass reported reading the frame target outside what the frame painted, so the audit is \
         not seeing this frame at all; a zero defect count from an audit that sees nothing is worth \
         nothing. The cards' reach crosses their chunk's edge, so the number cannot be zero unless \
         the record is empty"
    );
}
