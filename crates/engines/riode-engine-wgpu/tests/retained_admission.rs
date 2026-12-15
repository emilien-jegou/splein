// Responsibility: Proves a composite about to move is not retained, and that the refusal keys on the
// region rather than on the frame having shifted at all.

//! Retaining a composite whose region is inside a scroll shift's clip is a store for a hit that
//! cannot happen: the clip is in `writes` on every frame it covers, so the hit test refuses the entry
//! before it can be shown. The copy is paid every scroll frame and the bytes are held until
//! eviction, which is what a page of glass does while it is dragged.
//!
//! Three frames, all painting the whole scene so the card is definitely rebuilt in each one, and the
//! only difference is what moved:
//!
//! 1. nothing moves — the card is stored, so a copy is issued;
//! 2. a shift whose clip covers the card — the card is rebuilt and **not** stored;
//! 3. a shift whose clip is far away — the card is stored again, because its own pixels did not move.
//!
//! Counting copies counts stores here: every frame repaints the frame, so nothing is restored and the
//! only `copy_region` a composite can issue is the one that keeps it.

mod common;

use common::{frost, full_damage, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::Fill;

/// The card.
const CARD: (f32, f32, f32, f32) = (120.0, 80.0, 120.0, 90.0);
/// A corner clear of the card and of the reach its frost declares.
const CORNER: (f32, f32, f32, f32) = (8.0, 8.0, 24.0, 24.0);

fn rect(r: (f32, f32, f32, f32)) -> ResolvedRect {
    ResolvedRect::builder()
        .x(r.0)
        .y(r.1)
        .width(r.2)
        .height(r.3)
        .build()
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

fn scene() -> Scene {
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

    let mut chunk: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
    chunk.layer_id = Some(LayerId(7));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(7),
        rect: rect(CARD),
        extent: rect(CARD),
        paint: LayerPaint {
            composite: Some(frost()),
            ..LayerPaint::default()
        },
    });
    chunk.push(surface(
        ResolvedRect::builder()
            .x(CARD.0 + 4.0)
            .y(CARD.1 + 4.0)
            .width(CARD.2 - 8.0)
            .height(CARD.3 - 8.0)
            .build(),
        0x203040,
    ));
    chunk.push(SceneCommand::EndLayer { id: LayerId(7) });
    scene.push_chunk(chunk);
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
}

/// The whole frame repainted, plus one shift over `clip` — so the card is always rebuilt and the only
/// question left is whether it is stored.
fn full_with_shift(clip: (f32, f32, f32, f32)) -> DamageRegion {
    let mut damage = full_damage();
    damage.push_scroll_shift(rect(clip), Point::new(0.0, 8.0));
    damage
}

#[test]
fn a_card_inside_a_shift_is_not_retained() {
    let mut harness = Harness::new();
    let page = scene();

    // 1. Nothing moves: the card is built and kept, which is the behaviour the refusal has to leave
    //    alone everywhere else. A build issues more than one copy — the store, and whatever the
    //    effect chain needs — so the number is a baseline rather than a target.
    let (built, materials) = harness.frame(&page, &full_damage());
    assert!(materials > 0, "the first frame built no card");
    assert!(built > 0, "building a card issued no copy at all");

    // 2. A shift whose clip covers the card. It is rebuilt — the clip is in the write set — and the
    //    store is the one copy that must go missing.
    let (copies, materials) = harness.frame(&page, &full_with_shift(CARD));
    assert!(
        materials > 0,
        "the shifted frame did not rebuild the card, so nothing was admitted"
    );
    assert_eq!(
        copies,
        built - 1,
        "a composite was stored on a frame whose shift clip covers it, for a hit that cannot happen"
    );

    // 3. A shift somewhere else. The card's own pixels did not move, so it is kept as before —
    //    otherwise the rule would be "do not retain on any frame that scrolls", which is a different
    //    and much worse change.
    let (copies, materials) = harness.frame(&page, &full_with_shift(CORNER));
    assert!(
        materials > 0,
        "the corner-shifted frame did not rebuild the card"
    );
    assert_eq!(
        copies, built,
        "a shift that never touched the card stopped it being kept"
    );
}
