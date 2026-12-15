// Responsibility: Proves a card nested inside another card's content is retained on the same
// terms as one laid over the desktop.

//! Retention used to be root-only, on the argument that a nested layer composites into its
//! parent's content target whose pooling the cache does not track. It does not need to: the
//! retained copy goes through whatever target the composite lands on, so the host is a parameter
//! of the copy rather than a second code path.
//!
//! What the nested entry re-checks is the same set, and the interesting one is the capture rect.
//! These two cards have nested capture rects — the inner card's box plus its reach sits inside
//! the outer's — so a damage strip inside the outer's reach and outside the inner's is the frame
//! that separates them: the outer must rebuild, the inner must not, and the pixels must be the
//! ones the built frame had.

mod common;

use common::{assert_stable, frost, full_damage, pixel, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::Fill;

/// The outer card.
const OUTER: (f32, f32, f32, f32) = (120.0, 80.0, 120.0, 90.0);
/// The inner card, in the outer one's top-left corner.
const INNER: (f32, f32, f32, f32) = (130.0, 90.0, 40.0, 30.0);
/// Inside the outer card and clear of the inner card's box and of the reach it samples: the
/// frame that separates the two, because the outer has to redraw and the inner does not.
const STRIP: (f32, f32, f32, f32) = (200.0, 140.0, 40.0, 30.0);
/// A corner of the frame no card or reach covers.
const CORNER: (f32, f32, f32, f32) = (8.0, 8.0, 24.0, 24.0);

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

fn body(at: (f32, f32, f32, f32), color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect: rect(at),
        extent: rect(at),
        paint: LayerPaint {
            surface: Some(Fill::solid(riode_core::foundation::Color::hex(color)).into()),
            ..LayerPaint::default()
        },
    }
}

fn card(id: u64, at: (f32, f32, f32, f32), paint: fn() -> Chain) -> Vec<SceneCommand> {
    vec![
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect: rect(at),
            extent: rect(at),
            paint: LayerPaint {
                composite: Some(paint()),
                ..LayerPaint::default()
            },
        },
        body(
            (at.0 + 8.0, at.1 + 8.0, 20.0, 10.0),
            if id == 7 { 0x203040 } else { 0x405060 },
        ),
    ]
}

/// A page, a frosted card over it, and a second frosted card inside that card's content.
fn scene() -> Scene {
    let mut scene = Scene::new();
    let viewport = rect((0.0, 0.0, WIDTH as f32, HEIGHT as f32));

    let mut page = scene.new_chunk(viewport, Point::ZERO);
    page.push(body((0.0, 0.0, WIDTH as f32, HEIGHT as f32), 0xE0E0E0));
    scene.push_chunk(page);

    // One chunk holds both layers: a chunk's `layer_id` names one layer, and the second one is
    // keyed by the pair (chunk, ordinal) — which is what lets a nested composite be retained at
    // all. The chunk covers the frame, so what selects it is the damage, and what decides whether
    // each card is rebuilt is the region that damage covers.
    let mut outer: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
    outer.layer_id = Some(LayerId(7));
    for op in card(7, OUTER, frost) {
        outer.push(op);
    }
    for op in card(9, INNER, frost) {
        outer.push(op);
    }
    outer.push(SceneCommand::EndLayer { id: LayerId(9) });
    outer.push(SceneCommand::EndLayer { id: LayerId(7) });
    scene.push_chunk(outer);
    scene
}

struct Harness {
    renderer: WgpuRenderer,
    readback: ReadbackBuffer,
}

/// The three numbers a retained composite moves.
struct Census {
    materials: u32,
    pyramid: u32,
    copies: u32,
}

impl Harness {
    fn new() -> Self {
        let (renderer, readback) = renderer();
        set_encode_census_enabled(true);
        Self { renderer, readback }
    }

    fn frame(&mut self, scene: &Scene, damage: &DamageRegion) -> (Vec<u8>, Census) {
        self.renderer
            .render_scene_offscreen(scene, riode_core::foundation::Color::hex(0x101010), damage)
            .expect("render");
        let pixels = self
            .readback
            .readback_rgba8(self.renderer.gpu())
            .expect("readback");
        let census = self.renderer.last_encode_census().expect("census");
        (
            pixels,
            Census {
                materials: census.materials,
                pyramid: census.pyramid_passes,
                copies: census.copies,
            },
        )
    }
}

fn centre_of(r: (f32, f32, f32, f32)) -> (usize, usize) {
    ((r.0 + r.2 * 0.5) as usize, (r.1 + r.3 * 0.5) as usize)
}

#[test]
fn a_nested_card_is_reused_when_its_parent_has_to_rebuild() {
    let mut harness = Harness::new();
    let scene = scene();

    // 1. Both cards build: two captures, two chains of four levels each, two effect draws.
    let (built, census) = harness.frame(&scene, &full_damage());
    assert_eq!(
        (census.materials, census.pyramid),
        (2, 8),
        "the first frame did not build both cards"
    );
    let (ox, oy) = centre_of(OUTER);
    let (ix, iy) = centre_of(INNER);
    let inner_colour = pixel(&built, ix, iy);
    assert_ne!(
        pixel(&built, ox, oy),
        [0, 0, 0, 0],
        "the outer card did not draw"
    );

    // 2. Damage inside the outer card's reach but outside the inner card's: the outer rebuilds,
    //    the nested one is restored. One effect draw, one chain, and two copies — the outer's
    //    capture and the inner's restore.
    let (part, census) = harness.frame(&scene, &damage(STRIP));
    assert_eq!(
        census.materials, 1,
        "the nested card was rebuilt although nothing behind it moved"
    );
    assert_eq!(
        census.pyramid, 4,
        "a level chain was rebuilt for the nested card: one card's chain is four levels"
    );
    // Three copies: the outer card's capture, the outer composite kept for the next frame, and
    // the nested card's restore. The nested card's capture and chain did not run.
    assert_eq!(
        census.copies, 3,
        "expected capture, keep and restore, got {} copies",
        census.copies
    );
    assert_eq!(
        pixel(&part, ix, iy),
        inner_colour,
        "the restored nested card does not reproduce the built one"
    );
    assert_stable(&built, &part, Some(rect(STRIP)), "a nested restore");

    // 3. A frame that reaches neither card: both are reused, and nothing draws.
    let (quiet, census) = harness.frame(&scene, &damage(CORNER));
    assert_eq!(
        (census.materials, census.pyramid),
        (0, 0),
        "a frame that repainted only the corner rebuilt a card"
    );
    assert_stable(&built, &quiet, Some(rect(CORNER)), "two reused cards");
}
