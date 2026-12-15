// Responsibility: Measures what retention and fusion each save, and proves the two do not trade
// against one another.

//! Fusion and retention answer different questions about the same card, and the roadmap's earlier
//! heuristic — "fuse consecutive passes when their `Needs` allow" — was written before retention
//! existed, so it has to be restated in terms that survive it.
//!
//! The claim this measures: **fusion changes what a rebuild costs, retention decides whether there
//! is one.** A fused chain and a split chain draw different numbers of effects on the frame that
//! builds the card, and *the same* one copy on a frame that reuses it, because a reuse never
//! enters the chain at all. So the two levers compose: retention's saving is per frame that would
//! have rebuilt, fusion's is per rebuild frame, and neither can eat the other.
//!
//! The counter-example this rules out is the one that would make the roadmap wrong: if retention
//! were keyed on *groups* rather than on the layer, a fused card and a split card would have
//! different reuse behaviour, and fusion would silently become a retention decision.

mod common;

use common::{frost, full_damage, pixel, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::foundation::uniform::write_lane;
use riode_primitives::Fill;

const CARD: (f32, f32, f32, f32) = (120.0, 80.0, 120.0, 90.0);
const CORNER: (f32, f32, f32, f32) = (8.0, 8.0, 24.0, 24.0);

/// A pass that declares `isolate`, which is the one thing that closes a group: it forces the chain
/// to be materialised before it runs, so a chain of [`Frost`] plus this one is two draws.
pub struct Split;

impl Pass for Split {
    fn body(&self) -> &'static str {
        r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    (*payload).color = (*payload).color * uniforms.x;
}
"#
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lane(lanes, 0, 1.0);
    }

    fn needs(&self) -> Needs {
        Needs {
            content: true,
            backdrop: None,
            isolate: true,
        }
    }
}

fn rect(r: (f32, f32, f32, f32)) -> ResolvedRect {
    ResolvedRect::builder()
        .x(r.0)
        .y(r.1)
        .width(r.2)
        .height(r.3)
        .build()
}

fn damage(r: (f32, f32, f32, f32)) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(rect(r));
    damage
}

/// A page and one card, whose composite chain is `frost` alone or `frost` plus a group-closing
/// pass.
fn scene(split: bool) -> Scene {
    let mut scene = Scene::new();
    let viewport = rect((0.0, 0.0, WIDTH as f32, HEIGHT as f32));

    let mut page = scene.new_chunk(viewport, Point::ZERO);
    page.push(SceneCommand::DrawSurface {
        rect: viewport,
        extent: viewport,
        paint: LayerPaint {
            surface: Some(Fill::solid(riode_core::foundation::Color::hex(0xE0E0E0)).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(page);

    let composite = if split {
        Chain::from_boxes(vec![Box::new(common::Frost), Box::new(Split)])
    } else {
        frost()
    };
    let mut card: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
    card.layer_id = Some(LayerId(7));
    card.push(SceneCommand::BeginLayer {
        id: LayerId(7),
        rect: rect(CARD),
        extent: rect(CARD),
        paint: LayerPaint {
            composite: Some(composite),
            ..LayerPaint::default()
        },
    });
    card.push(SceneCommand::DrawSurface {
        rect: rect((CARD.0 + 8.0, CARD.1 + 8.0, 20.0, 10.0)),
        extent: rect((CARD.0 + 8.0, CARD.1 + 8.0, 20.0, 10.0)),
        paint: LayerPaint {
            surface: Some(Fill::solid(riode_core::foundation::Color::hex(0x203040)).into()),
            ..LayerPaint::default()
        },
    });
    card.push(SceneCommand::EndLayer { id: LayerId(7) });
    scene.push_chunk(card);
    scene
}

struct Census {
    materials: u32,
    pyramid: u32,
    copies: u32,
}

fn frames(
    mut renderer: WgpuRenderer,
    mut readback: ReadbackBuffer,
    split: bool,
) -> (Vec<u8>, Census, Vec<u8>, Census) {
    let scene = scene(split);
    let mut frame = |damage: &DamageRegion| {
        renderer
            .render_scene_offscreen(&scene, riode_core::foundation::Color::hex(0x101010), damage)
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        let census = renderer.last_encode_census().expect("census");
        (
            pixels,
            Census {
                materials: census.materials,
                pyramid: census.pyramid_passes,
                copies: census.copies,
            },
        )
    };
    let (built, build_census) = frame(&full_damage());
    let (reused, reuse_census) = frame(&damage(CORNER));
    (built, build_census, reused, reuse_census)
}

fn run(split: bool) -> (Vec<u8>, Census, Vec<u8>, Census) {
    let (renderer, readback) = renderer();
    set_encode_census_enabled(true);
    frames(renderer, readback, split)
}

#[test]
fn a_split_chain_costs_more_to_build_and_nothing_extra_to_reuse() {
    let fused = run(false);
    let split = run(true);

    // Building: the split chain draws its two groups, the fused one draws one.
    assert_eq!(
        fused.1.materials, 1,
        "the fused chain should be one draw, got {}",
        fused.1.materials
    );
    assert_eq!(
        split.1.materials, 2,
        "the split chain should be two draws, got {}",
        split.1.materials
    );
    // The level chain belongs to the capture, not to the composite, so fusing cannot change it.
    assert_eq!(
        fused.1.pyramid, split.1.pyramid,
        "fusion changed the capture pyramid ({} vs {})",
        fused.1.pyramid, split.1.pyramid
    );

    // Reusing: one copy, whatever the chain would have drawn. This is the claim that makes the
    // two levers independent.
    for (name, arm) in [("fused", &fused), ("split", &split)] {
        assert_eq!(
            arm.3.materials, 0,
            "the {name} card was drawn again on a frame that repainted only the corner"
        );
        assert_eq!(
            arm.3.pyramid, 0,
            "the {name} card's level chain was rebuilt on a frame that repainted only the corner"
        );
        assert_eq!(
            arm.3.copies, 1,
            "reusing the {name} card should be one copy, got {}",
            arm.3.copies
        );
        // And the pixels are the built frame's, still.
        let (cx, cy) = (
            (CARD.0 + CARD.2 * 0.5) as usize,
            (CARD.1 + CARD.3 * 0.5) as usize,
        );
        assert_eq!(
            pixel(&arm.2, cx, cy),
            pixel(&arm.0, cx, cy),
            "the reused {name} card does not reproduce the built one"
        );
    }

    // The two arms must *agree* on the reuse frame: retention's saving is the same either way,
    // which is what "fusion is not a retention decision" means.
    assert_eq!(fused.3.copies, split.3.copies);
}
