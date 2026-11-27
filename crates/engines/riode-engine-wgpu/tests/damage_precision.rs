//! Damage is only as good as the region it agrees to repaint, and repainting too much is
//! invisible in the pixels: this file is the probe for the *cost*, not the appearance.
//!
//! `DamagePlan` answers "which screen region changed" from geometry. An effect forces a second
//! question — "which output depends on it" — because a pass samples the backdrop away from its
//! own box. The first version of that answer widened the damage to the bounds of the chunk the
//! effect was batched into, which is correct and useless: a chunk holds everything a compile pass
//! grouped together and is frequently the whole viewport, so one moving marker repainted the
//! frame.
//!
//! The scene here is the smallest one that separates the two answers. A card samples the backdrop
//! 40 px to the *right* of each fragment, so it depends on backdrop just outside its own box. A
//! marker moves in two places: far to the left, outside that footprint, and just to the right of
//! the card, inside it. The first must cost its own pixels and nothing else; the second must
//! repaint the card. Both frames must still equal a full redraw, so precision cannot be bought by
//! under-reporting.

mod common;

use common::{paint, renderer as fresh, HEIGHT, WIDTH};
use riode::foundation::{
    Chain, DamageRegion, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::WgpuRenderer;
use riode_primitives::Fill;

/// The card, in logical px. `CARD.2 = 160` is its width, so `LOOK` below reaches 40 px past its
/// right edge and nowhere else.
const CARD: (f32, f32, f32, f32) = (120.0, 60.0, 160.0, 100.0);
/// How far right of each fragment the pass samples.
const LOOK: f32 = 40.0;
/// The marker, in logical px.
const MARKER: f32 = 20.0;
/// Far left of the card, and outside its footprint.
const OUTSIDE_X: f32 = 10.0;
/// Between the card's right edge (280) and the footprint's (320), so inside the footprint and
/// outside the card.
const INSIDE_X: f32 = 292.0;
const MARKER_Y: f32 = 100.0;

const LOOK_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(40.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

/// Copies the backdrop 40 px to the right, and declares it.
struct LookRight;

impl Pass for LookRight {
    fn wgsl(&self) -> &'static str {
        LOOK_WGSL
    }

    fn uniform_size(&self) -> usize {
        0
    }

    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(LOOK))
    }
}

fn card() -> ResolvedRect {
    ResolvedRect::new(CARD.0, CARD.1, CARD.2, CARD.3)
}

fn marker(x: f32) -> ResolvedRect {
    ResolvedRect::new(x, MARKER_Y, MARKER, MARKER)
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32));
    damage
}

fn moved(from: f32, to: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(marker(from));
    damage.push(marker(to));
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

/// Base and marker in one chunk, the sampling card in the next, so the card's composite reads a
/// backdrop the marker is drawn into.
fn scene(marker_x: f32) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0xFFFFFF));
    base.push(solid(marker(marker_x), 0x000000));
    scene.push_chunk(base);

    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card(),
        extent: card(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(LookRight)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card(), 0x000000));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    // Stationary: not rebuilt this frame. A `fresh` layer that paints straight onto the frame
    // target is recorded and erased by name on the next frame (`stale_root_layers`), which is a
    // repaint reason of its own and would hide the footprint question this file asks.
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// Repainted area in logical px, over the frame the renderer just drew.
fn repainted(renderer: &WgpuRenderer) -> (f32, Vec<ResolvedRect>) {
    let rects = renderer.last_repaint().to_vec();
    let area = rects
        .iter()
        .map(|rect| rect.width.max(0.0) * rect.height.max(0.0))
        .sum();
    (area, rects)
}

fn covers(rects: &[ResolvedRect], rect: &ResolvedRect) -> bool {
    rects.iter().any(|candidate| {
        candidate.contains_rect(rect) || {
            // A union of touching rects counts too: `DamageRegion::push` merges them, but a
            // probe should not depend on which side of that it lands.
            let c = candidate;
            c.x <= rect.x
                && c.y <= rect.y
                && c.x + c.width >= rect.x + rect.width
                && c.y + c.height >= rect.y + rect.height
        }
    })
}

/// A change outside an effect's footprint costs its own pixels, and the frame still matches a
/// full redraw of the same scene.
#[test]
fn a_change_outside_the_footprint_costs_only_itself() {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &scene(OUTSIDE_X), &full_damage());

    let partial = paint(
        &mut renderer,
        &mut readback,
        &scene(OUTSIDE_X + 40.0),
        &moved(OUTSIDE_X, OUTSIDE_X + 40.0),
    );
    let (area, rects) = repainted(&renderer);

    let (mut reference, mut reference_readback) = fresh();
    let full = paint(
        &mut reference,
        &mut reference_readback,
        &scene(OUTSIDE_X + 40.0),
        &full_damage(),
    );

    let marker_area = MARKER * MARKER;
    assert!(
        !covers(&rects, &card()),
        "the card samples {LOOK} px to the right of each fragment, so a marker at x = {OUTSIDE_X} \
         is nowhere near its footprint; the frame repainted {rects:?} anyway"
    );
    assert!(
        area <= 3.0 * marker_area,
        "a moved {MARKER}x{MARKER} marker repainted {area} px ({rects:?}); the frame pays for the \
         chunk the effect is batched into rather than for the effect's footprint"
    );

    let differing = partial
        .chunks(4)
        .zip(full.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differing == 0,
        "{differing} px of the frame differ from a full redraw: the region above is precise but \
         not sufficient"
    );
}

/// A change inside the footprint repaints the effect, even though the effect's own box never
/// moved, and the frame matches a full redraw.
#[test]
fn a_change_inside_the_footprint_repaints_the_reader() {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &scene(INSIDE_X), &full_damage());

    let partial = paint(
        &mut renderer,
        &mut readback,
        &scene(INSIDE_X + 20.0),
        &moved(INSIDE_X, INSIDE_X + 20.0),
    );
    let (_, rects) = repainted(&renderer);

    let (mut reference, mut reference_readback) = fresh();
    let full = paint(
        &mut reference,
        &mut reference_readback,
        &scene(INSIDE_X + 20.0),
        &full_damage(),
    );

    assert!(
        covers(&rects, &card()),
        "the marker at x = {INSIDE_X} is inside the card's footprint (card ends at {}, footprint \
         at {}), so the card's pixels depend on it and its box has to repaint; the frame repainted \
         {rects:?}",
        CARD.0 + CARD.2,
        CARD.0 + CARD.2 + LOOK
    );

    let differing = partial
        .chunks(4)
        .zip(full.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differing == 0,
        "{differing} px of the frame differ from a full redraw, so the widened region still misses \
         a dependency"
    );
}
