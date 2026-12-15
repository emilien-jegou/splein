// Responsibility: Proves a backdrop-reading card is reused when nothing behind it changed, and
// rebuilt the moment something does.

//! A glass card cannot be retained the way a text run is. Its *content* is cheap; what costs is the
//! capture copy, the level chain and the effect draw, and all three run at `EndLayer`. So what is
//! kept is the composite's **output** — the frame's pixels for the card's rect, effect included —
//! and reusing it is a texture copy.
//!
//! That is only sound while the pixels the composite sampled are still the pixels it was built
//! from, so the cache asks the damage claim: a frame that repaints anywhere inside the card's
//! capture rect rebuilds, a frame that repaints elsewhere reuses. This probe asserts both, through
//! the encoder census (a reuse issues no effect draw and builds no pyramid) and through the pixels
//! (a reuse must reproduce the built frame exactly, a rebuild must show the new backdrop).

mod common;

use common::{frost, pixel, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::Fill;

/// The card: small enough that its capture rect leaves most of the frame out of it.
const CARD: (f32, f32, f32, f32) = (120.0, 80.0, 120.0, 90.0);
/// A corner far from the card, and from the reach its frost declares.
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
    // Both chunks cover the frame, so any single region selects them; what the card's cache reads
    // is whether that region reaches the card's capture.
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

/// A page, and a frosted card over it in its own layer-carrying chunk.
fn scene(page_color: u32) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();

    let mut page = scene.new_chunk(viewport, Point::ZERO);
    page.push(surface(viewport, page_color));
    scene.push_chunk(page);

    // The chunk covers the frame but carries the card's identity, which is what the retained-layer
    // cache keys on: a chunk that only covered the card could never be replayed without the damage
    // reaching the card itself.
    let mut card_chunk: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
    card_chunk.layer_id = Some(LayerId(7));
    card_chunk.push(SceneCommand::BeginLayer {
        id: LayerId(7),
        rect: rect(CARD),
        extent: rect(CARD),
        paint: LayerPaint {
            composite: Some(frost()),
            ..LayerPaint::default()
        },
    });
    // The card's own content: nothing visible, but enough for the layer to have a body.
    card_chunk.push(surface(
        ResolvedRect::builder()
            .x(CARD.0 + 8.0)
            .y(CARD.1 + 8.0)
            .width(20.0)
            .height(10.0)
            .build(),
        0x203040,
    ));
    card_chunk.push(SceneCommand::EndLayer { id: LayerId(7) });
    scene.push_chunk(card_chunk);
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

    /// One frame: the pixels, and the encoder's account of what it cost.
    fn frame(&mut self, scene: &Scene, damage: &DamageRegion) -> (Vec<u8>, Census) {
        self.renderer
            .render_scene_offscreen(scene, riode_core::foundation::Color::hex(0x101010), damage)
            .expect("render");
        let pixels = self
            .readback
            .readback_rgba8(self.renderer.gpu())
            .expect("readback");
        let census = self.renderer.last_encode_census().expect("census");
        (pixels, Census::of(&census))
    }
}

/// The three numbers a retained composite moves.
struct Census {
    materials: u32,
    pyramid: u32,
    copies: u32,
}

impl Census {
    fn of(census: &riode_engine_wgpu::EncodeCensus) -> Self {
        Self {
            materials: census.materials,
            pyramid: census.pyramid_passes,
            copies: census.copies,
        }
    }
}

/// The card's centre, in pixels: inside the card, so the frost's own output is what is read.
fn centre() -> (usize, usize) {
    (
        (CARD.0 + CARD.2 * 0.5) as usize,
        (CARD.1 + CARD.3 * 0.5) as usize,
    )
}

#[test]
fn a_card_is_reused_until_something_behind_it_moves() {
    let mut harness = Harness::new();
    let first = scene(0xE0E0E0);

    // 1. Build: a capture, a level chain, an effect draw.
    let (built, census) = harness.frame(&first, &damage((0.0, 0.0, WIDTH as f32, HEIGHT as f32)));
    assert!(
        census.materials > 0 && census.pyramid > 0,
        "the first frame did not build the card (materials {}, pyramid {})",
        census.materials,
        census.pyramid
    );
    let (cx, cy) = centre();
    let card_colour = pixel(&built, cx, cy);

    // 2. A frame that repaints only the far corner: the card's backdrop is untouched, so its
    //    composite is reused — no effect draw, no pyramid, one copy, and the same pixels.
    let (reused, census) = harness.frame(&first, &damage(CORNER));
    assert_eq!(
        census.materials, 0,
        "the card's effect was drawn again on a frame that repainted only the corner"
    );
    assert_eq!(
        census.pyramid, 0,
        "the card's level chain was rebuilt on a frame that repainted only the corner"
    );
    assert_eq!(
        census.copies, 1,
        "a reused composite is one copy, and this frame issued {}",
        census.copies
    );
    assert_eq!(
        pixel(&reused, cx, cy),
        card_colour,
        "the reused frame does not reproduce the built one at the card's centre"
    );
    common::assert_stable(&built, &reused, Some(rect(CORNER)), "a reused card");

    // 3. The page behind the card changes and the damage reaches the card: rebuild, and the new
    //    backdrop must be visible through the frost.
    let second = scene(0x3050C0);
    let (changed, census) = harness.frame(&second, &damage(CARD));
    assert!(
        census.materials > 0,
        "the card was reused after the page under it changed"
    );
    assert_ne!(
        pixel(&changed, cx, cy),
        card_colour,
        "the card still shows the old backdrop after the page under it changed"
    );
}

#[test]
fn a_wider_damage_that_misses_the_card_still_reuses_it() {
    let mut harness = Harness::new();
    let page = scene(0xE0E0E0);
    harness.frame(&page, &damage((0.0, 0.0, WIDTH as f32, HEIGHT as f32)));

    // The whole top strip, which reaches the frame's width but stops above the card's capture.
    let strip = (0.0, 0.0, WIDTH as f32, 20.0);
    let (_, census) = harness.frame(&page, &damage(strip));
    assert_eq!(
        census.materials, 0,
        "a damage strip above the card rebuilt it: its capture rect is being read as the layer box"
    );
}

/// A scroll shift is a write with no rect: the retained-pixel blit moves *every* pixel inside its
/// clip, so a card that sampled those pixels has a stale backdrop even though `damage.rects()` is
/// empty. II.5.3 is that sentence applied to the cache, and the frame is otherwise identical to the
/// reuse case above — same scene, no rect damage — so the only thing that can make it rebuild is the
/// shift.
#[test]
fn a_scrolled_backdrop_invalidates_the_card() {
    let mut harness = Harness::new();
    let page = scene(0xE0E0E0);
    harness.frame(&page, &damage((0.0, 0.0, WIDTH as f32, HEIGHT as f32)));

    // The card's own box moves by eight pixels: nothing repaints, and the pixels under the card are
    // not the pixels the retained composite was built from.
    let mut shifted = DamageRegion::new();
    shifted.push_scroll_shift(rect(CARD), Point::new(0.0, 8.0));
    let (_, census) = harness.frame(&page, &shifted);
    assert!(
        census.materials > 0,
        "the card was reused across a scroll shift that moved its backdrop"
    );
    assert!(
        census.pyramid > 0,
        "the card's level chain was not rebuilt across a scroll shift"
    );

    // Control: a shift whose clip is nowhere near the card writes nothing the card samples.
    let mut elsewhere = DamageRegion::new();
    elsewhere.push_scroll_shift(rect(CORNER), Point::new(0.0, 8.0));
    let (_, census) = harness.frame(&page, &elsewhere);
    assert_eq!(
        census.materials, 0,
        "a scroll shift outside the card's capture rebuilt it"
    );
}
