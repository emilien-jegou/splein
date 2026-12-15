// Responsibility: Proves cards over one backdrop share its capture — copy and level chain both —
// and that a card whose backdrop another card painted does not.

//! The snapshot is surface-sized and the chain is built over it, so twenty cards over one wallpaper
//! perform the *same* copy twenty times and rebuild the *same* chain twenty times. Sharing is sound
//! on a statement about pixels: the snapshot must still hold, inside the region the card samples,
//! what the frame target holds now. That is true for cards that do not paint over each other's
//! capture, and false the moment one does.
//!
//! These two scenes are the same two cards in the same frame, differing only in whether the first
//! one's composite reaches the second one's capture rect. The census is exact, so the assertion is
//! the difference: one capture and one chain when they may share, two of each when they may not.

mod common;

use common::{frost, full_damage, look_right, pixel, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneChunk;
use riode_engine_wgpu::{set_encode_census_enabled, ReadbackBuffer, WgpuRenderer};
use riode_primitives::Fill;

const LEFT: (f32, f32, f32, f32) = (20.0, 60.0, 90.0, 60.0);
/// Far enough that nothing the first card paints reaches its capture rect (its box plus the 24 px
/// reach `Frost` samples).
const RIGHT: (f32, f32, f32, f32) = (200.0, 60.0, 90.0, 60.0);
/// Drawn where its composite lands inside the other card's capture rect — the card drawn after it
/// must then see that frost behind it, so the two cannot read one copy taken before either.
const OVERLAP: (f32, f32, f32, f32) = (150.0, 60.0, 90.0, 60.0);

fn rect(r: (f32, f32, f32, f32)) -> ResolvedRect {
    ResolvedRect::builder()
        .x(r.0)
        .y(r.1)
        .width(r.2)
        .height(r.3)
        .build()
}

fn card_with(id: u64, at: (f32, f32, f32, f32), composite: Chain) -> Vec<SceneCommand> {
    vec![
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect: rect(at),
            extent: rect(at),
            paint: LayerPaint {
                composite: Some(composite),
                ..LayerPaint::default()
            },
        },
        SceneCommand::DrawSurface {
            rect: rect((at.0 + 8.0, at.1 + 8.0, 20.0, 10.0)),
            extent: rect((at.0 + 8.0, at.1 + 8.0, 20.0, 10.0)),
            paint: LayerPaint {
                surface: Some(Fill::solid(riode_core::foundation::Color::hex(0x203040)).into()),
                ..LayerPaint::default()
            },
        },
        SceneCommand::EndLayer { id: LayerId(id) },
    ]
}

/// A page and two cards; `first` is where the card drawn *before* the other one is.
fn scene(first: (f32, f32, f32, f32), page: u32) -> Scene {
    two_cards(first, page, (frost(), frost()))
}

/// A page and two cards, `(first, second)` being the composite each one is drawn with.
fn two_cards(first: (f32, f32, f32, f32), page: u32, composites: (Chain, Chain)) -> Scene {
    let (first_composite, second_composite) = composites;
    let mut scene = Scene::new();
    let viewport = rect((0.0, 0.0, WIDTH as f32, HEIGHT as f32));

    let mut page_chunk = scene.new_chunk(viewport, Point::ZERO);
    page_chunk.push(SceneCommand::DrawSurface {
        rect: viewport,
        extent: viewport,
        paint: LayerPaint {
            surface: Some(Fill::solid(riode_core::foundation::Color::hex(page)).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(page_chunk);

    let mut cards: SceneChunk = scene.new_chunk(viewport, Point::ZERO);
    cards.layer_id = Some(LayerId(1));
    for op in card_with(1, first, first_composite) {
        cards.push(op);
    }
    for op in card_with(2, RIGHT, second_composite) {
        cards.push(op);
    }
    scene.push_chunk(cards);
    scene
}

struct Census {
    materials: u32,
    pyramid: u32,
    copies: u32,
}

fn run(first: (f32, f32, f32, f32)) -> (Vec<u8>, Census) {
    let (mut renderer, mut readback): (WgpuRenderer, ReadbackBuffer) = renderer();
    set_encode_census_enabled(true);
    frame(
        &mut renderer,
        &mut readback,
        &scene(first, 0xE0E0E0),
        &full_damage(),
    )
}

fn frame(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> (Vec<u8>, Census) {
    renderer
        .render_scene_offscreen(scene, riode_core::foundation::Color::hex(0x101010), damage)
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
}

fn centre_of(r: (f32, f32, f32, f32)) -> (usize, usize) {
    ((r.0 + r.2 * 0.5) as usize, (r.1 + r.3 * 0.5) as usize)
}

#[test]
fn two_cards_over_one_backdrop_share_one_capture_and_one_chain() {
    let (_, census) = run(LEFT);
    assert_eq!(
        census.materials, 2,
        "both cards should still draw, got {}",
        census.materials
    );
    assert_eq!(
        census.pyramid, 4,
        "the second card rebuilt the level chain of a capture that already had one ({} passes)",
        census.pyramid
    );
    // Two keeps (each card's composite is worth keeping) and one capture.
    assert_eq!(
        census.copies, 3,
        "expected one capture and two keeps, got {} copies",
        census.copies
    );
}

#[test]
fn a_card_whose_backdrop_another_card_painted_captures_for_itself() {
    let (_, census) = run(OVERLAP);
    assert_eq!(
        census.pyramid, 8,
        "a card joined a capture that the other card had already painted over ({} passes)",
        census.pyramid
    );
    assert_eq!(
        census.copies, 4,
        "expected two captures and two keeps, got {} copies",
        census.copies
    );
}

#[test]
fn a_card_of_another_radius_does_not_read_the_other_cards_snapshot() {
    // Two cards that never reach each other, so nothing has painted inside the second one's
    // capture and the ledger's write test passes. What differs is the *chain depth*: the pool
    // matches a snapshot on `(surface size, depth)`, so these two capture into two different
    // textures. Answering "the snapshot already holds it" by depth alone left the clear card
    // sampling a texture nothing had written, and a lens reports that as colour it never had.
    let (mut renderer, mut readback) = renderer();
    set_encode_census_enabled(true);
    let scene = two_cards(LEFT, 0xE0E0E0, (frost(), look_right()));
    let (pixels, census) = frame(&mut renderer, &mut readback, &scene, &full_damage());

    let (bx, by) = centre_of(RIGHT);
    let seen = pixel(&pixels, bx, by);
    // The clear lens shows the page itself, 40 px to the right of each fragment — flat grey.
    assert!(
        seen[0] > 0x80 && seen[1] > 0x80 && seen[2] > 0x80,
        "the second card read a snapshot that was never copied into ({seen:?})"
    );
    assert_eq!(
        census.copies, 4,
        "expected two captures and two keeps, got {} copies",
        census.copies
    );
    assert_eq!(
        census.pyramid, 4,
        "the clear card built a level chain it does not sample ({} passes)",
        census.pyramid
    );
}

#[test]
fn a_shared_capture_shows_the_new_backdrop_when_the_page_changes() {
    let (mut renderer, mut readback) = renderer();
    set_encode_census_enabled(true);
    let before = scene(LEFT, 0xE0E0E0);
    let after = scene(LEFT, 0x2040C0);
    let (built, _) = frame(&mut renderer, &mut readback, &before, &full_damage());
    let (changed, census) = frame(&mut renderer, &mut readback, &after, &full_damage());

    // Both cards rebuilt, and both must show the new page through the frost: a capture that was
    // shared when it should not have been would leave one of them on the old colour.
    assert_eq!(
        census.materials, 2,
        "a full repaint should redraw both cards, got {}",
        census.materials
    );
    let (rx, ry) = centre_of(RIGHT);
    let (lx, ly) = centre_of(LEFT);
    // Two cards, one page: the frost they show has to agree, shared capture or not. A couple of
    // levels of 8-bit rounding apart is the kernel, not the cache.
    assert_ne!(
        pixel(&built, rx, ry),
        pixel(&changed, rx, ry),
        "the right card still shows the old page after it changed"
    );
    assert_ne!(
        pixel(&built, lx, ly),
        pixel(&changed, lx, ly),
        "the left card still shows the old page after it changed"
    );
    let (right, left) = (pixel(&changed, rx, ry), pixel(&changed, lx, ly));
    let worst = (0..3)
        .map(|channel| (right[channel] as i32 - left[channel] as i32).abs())
        .max()
        .unwrap_or(0);
    assert!(
        worst <= 2,
        "two cards over one flat page show different frost ({right:?} vs {left:?})"
    );
}
