//! The dependency damage has to answer is not a backdrop-only question.
//!
//! A pass that samples its *own content* at a distance reads texels its layer does not write at
//! this fragment. The content target is cleared to transparent everywhere and painted only inside
//! the layer's box, so a partial repaint that clips the box leaves the sampled neighbours
//! transparent where a full redraw would have had content -- and the difference lands on pixels
//! *inside* the clip, which is the opposite of the usual "stale outside the damage" failure.
//!
//! `damage_precision.rs` covers the same mechanism for the parent capture. This file exists
//! separately only because a probe binary that needs two shaders is already at the code-line
//! budget; the property is one property, stated twice because a pass can break it two ways.

mod common;

use common::{paint, renderer as fresh, HEIGHT, WIDTH};
use riode_core::foundation::{
    Chain, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The card, in logical px.
const CARD: (f32, f32, f32, f32) = (100.0, 60.0, 120.0, 80.0);
/// How far right of each fragment the pass reads its own content.
const CONTENT_LOOK: f32 = 8.0;

/// Content, sampled `CONTENT_LOOK` px to the right of each fragment. The card therefore displays
/// its own content shifted left, and its right-hand columns read texels beyond the card's box.
struct LookAside;

const CONTENT_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let size = vec2<f32>(textureDimensions(content_tex, 0));
    let uv = (*payload).uv + vec2<f32>(8.0, 0.0) / size;
    (*payload).color = textureSampleLevel(content_tex, pass_sampler, uv, 0.0);
}
"#;

impl Pass for LookAside {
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
        Reach::sampling(Outsets::all(CONTENT_LOOK))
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

/// One isolated card whose composite reads its own content sideways, over a flat background.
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
            composite: Some(Chain::from_boxes(vec![Box::new(LookAside)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card(), 0x000000));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// Damage covering only the card's left half: a partial repaint of a layer whose composite samples
/// content at a distance. The frame must still match a full redraw.
#[test]
fn a_content_reader_repaints_its_whole_box() {
    let (mut renderer, mut readback) = fresh();
    paint(
        &mut renderer,
        &mut readback,
        &content_scene(),
        &full_damage(),
    );

    let mut left_half = DamageRegion::new();
    left_half.push(
        ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2 / 2.0)
            .height(CARD.3)
            .build(),
    );
    let partial = paint(&mut renderer, &mut readback, &content_scene(), &left_half);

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
         samples its content {CONTENT_LOOK} px to the right, so the columns just inside the clip \
         read texels the partial repaint left transparent -- the layer's whole box has to be in \
         the clip, not just the damaged sliver",
        worst.1,
        worst.2,
        worst.0
    );
}
