// Responsibility: Proves a composite is judged against what the frame has painted, not against the
// damage it was planned around.

//! The damage is a prediction made before the first op runs, so it cannot contain what the frame
//! itself re-composites. Two cards whose sampling reaches overlap make that visible: a change inside
//! A's capture rebuilds A, A's output changes inside A's own box, and B — whose capture reaches over
//! that box — sampled pixels that are no longer there. The damage says nothing about A's box, so on
//! a set closed before the frame painted, B is reused and shows A's glass as A no longer is.
//!
//! The measurement is *relative on purpose*. A reused composite is one copy and no draws, a rebuilt
//! one is draws and a copy of its own (the store), so the copy count cannot tell the two apart — the
//! first version of this probe asserted zero copies and measured four. What separates them is a
//! second fixture with the same damage and the same two cards, moved apart until B's capture no
//! longer reaches A's box: the overlapping frame must run **more material draws**, because B has to
//! rebuild in one and may be reused in the other. That comparison is a count of work, not a
//! judgement about colours, and it is the same in either fixture on the broken code — which is
//! exactly the difference the assertion is looking for.

mod common;

use common::{frost, full_damage, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::Fill;

type Card = (f32, f32, f32, f32);

/// Two cards 100x60, one above the other. `frost` samples 24 px past its box, so this A's box
/// (y 20..80) reaches into this B's capture (y 66..174) by 14 px.
const A_OVER: Card = (100.0, 20.0, 100.0, 60.0);
const B_OVER: Card = (100.0, 90.0, 100.0, 60.0);
/// Inside `A_OVER`'s capture, outside `B_OVER`'s.
const NEAR_A_OVER: Card = (110.0, 30.0, 8.0, 8.0);

/// The same pair, side by side, far enough apart that neither reaches the other.
const A_SPLIT: Card = (20.0, 10.0, 100.0, 60.0);
const B_SPLIT: Card = (200.0, 10.0, 100.0, 60.0);
/// The same *role*: inside `A_SPLIT`'s capture, outside `B_SPLIT`'s.
const NEAR_A_SPLIT: Card = (30.0, 20.0, 8.0, 8.0);

/// Outside both captures, wherever the cards are: the frame where every card may be reused.
const FAR: Card = (10.0, 190.0, 4.0, 4.0);

fn rect(r: Card) -> ResolvedRect {
    ResolvedRect::builder()
        .x(r.0)
        .y(r.1)
        .width(r.2)
        .height(r.3)
        .build()
}

fn damage(r: Card) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(rect(r));
    damage
}

fn surface(r: ResolvedRect, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect: r,
        extent: r,
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    }
}

/// A page with two frosted cards on it, each in its own layer-carrying chunk.
fn scene(a: Card, b: Card) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();

    let mut page = scene.new_chunk(viewport, Point::ZERO);
    page.push(surface(viewport, 0xE0E0E0));
    scene.push_chunk(page);

    for (index, card) in [a, b].into_iter().enumerate() {
        let id = LayerId(7 + index as u64);
        // The chunk covers the frame but carries the card's identity, which is what the retained
        // cache keys on: a chunk that only covered the card could never be replayed without the
        // damage reaching the card itself.
        let mut chunk: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
        chunk.layer_id = Some(id);
        chunk.push(SceneCommand::BeginLayer {
            id,
            rect: rect(card),
            extent: rect(card),
            paint: LayerPaint {
                composite: Some(frost()),
                ..LayerPaint::default()
            },
        });
        chunk.push(surface(
            ResolvedRect::builder()
                .x(card.0 + 4.0)
                .y(card.1 + 4.0)
                .width(card.2 - 8.0)
                .height(card.3 - 8.0)
                .build(),
            0x203040,
        ));
        chunk.push(SceneCommand::EndLayer { id });
        scene.push_chunk(chunk);
    }
    scene
}

struct Harness {
    renderer: WgpuRenderer,
    readback: ReadbackBuffer,
}

impl Harness {
    fn new() -> Self {
        let (renderer, readback) = renderer();
        set_encode_census_enabled(true);
        Self { renderer, readback }
    }

    /// One frame: the copies it issued and the material draws it ran.
    fn frame(&mut self, scene: &Scene, damage: &DamageRegion) -> (u32, u32) {
        self.renderer
            .render_scene_offscreen(scene, Color::hex(0x101010), damage)
            .expect("render");
        let _ = self
            .readback
            .readback_rgba8(self.renderer.gpu())
            .expect("readback");
        let census = self.renderer.last_encode_census().expect("census");
        (census.copies, census.materials)
    }

    /// Builds both cards, then paints `near` and answers what that frame cost.
    fn near_card_cost(&mut self, a: Card, b: Card, near: Card) -> u32 {
        let page = scene(a, b);
        harness_warm(self, &page);
        let (_, materials) = self.frame(&page, &damage(near));
        materials
    }
}

/// The full frame every measurement here starts from: both cards built and stored.
fn harness_warm(harness: &mut Harness, page: &Scene) {
    let (_, materials) = harness.frame(page, &full_damage());
    assert!(materials > 0, "the first frame built neither card");
}

#[test]
fn a_rebuilt_neighbour_invalidates_the_card_that_sampled_it() {
    // The cache works at all: a frame outside both captures restores both cards and draws nothing.
    let mut overlapping = Harness::new();
    let page = scene(A_OVER, B_OVER);
    harness_warm(&mut overlapping, &page);
    let (copies, materials) = overlapping.frame(&page, &damage(FAR));
    assert_eq!(
        (copies, materials),
        (2, 0),
        "a frame outside both captures should have restored both cards and drawn nothing"
    );

    // The measurement: one damage inside A's capture only. Where B's capture reaches over A's box,
    // B has to rebuild as well, and the frame runs strictly more draws than the same damage does
    // when the two cards are too far apart to see each other.
    let materials_over = overlapping.near_card_cost(A_OVER, B_OVER, NEAR_A_OVER);
    let mut split = Harness::new();
    let materials_split = split.near_card_cost(A_SPLIT, B_SPLIT, NEAR_A_SPLIT);

    assert!(
        materials_split > 0,
        "the split fixture rebuilt nothing, so it is not a baseline for the overlapping one"
    );
    assert!(
        materials_over > materials_split,
        "a card whose neighbour was rebuilt ran {materials_over} draws against the separated \
         fixture's {materials_split}: nothing in the overlapping frame was invalidated by the paint \
         that landed under it"
    );
}
