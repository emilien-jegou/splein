// Responsibility: A frame's damage must cover every pixel an effect's sampling can change.

//! `DamagePlan` answers one question from node geometry: *which screen region changed*. An
//! effect makes a second question necessary — *which output pixels depend on the region that
//! changed* — and the two are not the same answer, because a pass samples the backdrop away
//! from its own box.
//!
//! The scene below is the smallest one that separates them. A card sits at `CARD`; its pass
//! reads the capture 40 px to the *right* of each fragment, so the card's right-hand columns
//! display whatever lies 40 px beyond them. An orb moves from just outside the card's box to
//! just outside it a little further along, which changes those columns and touches nothing in
//! the card's own box.
//!
//! The property is stated over the whole frame so it cannot be satisfied by accident: after the
//! damaged frame, the frame must equal a full redraw of the same scene. If the damage only
//! covers the orb, the card keeps its stale columns and this fails on them — which is the
//! "dependency-aware damage" item of Part II, expressed as an equality.

use riode::foundation::{
    Chain, Color, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 400;
const H: u32 = 300;
/// The card below, in logical px.
const CARD: (f32, f32, f32, f32) = (120.0, 90.0, 160.0, 120.0);
/// How far right of each fragment the pass samples. `CARD.2 = 160` is the card's width, so the
/// rightmost columns read the backdrop *outside* the card's box.
const LOOK: f32 = 40.0;
/// A square drawn behind the card, in logical px. `ORB_X` is outside the card's right edge.
const ORB: f32 = 10.0;
const ORB_Y: f32 = 120.0;
const ORB_X: f32 = 286.0;
/// How far the square travels between the two frames: far enough to leave the card's stale
/// columns visibly different, small enough to stay outside the card's box.
const STEP: f32 = 10.0;

/// Writes the capture 40 px to the right of each fragment, so the card displays the backdrop
/// beyond its own box.
struct LookRight;

const LOOK_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(40.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

impl Pass for LookRight {
    fn body(&self) -> &'static str {
        LOOK_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(LOOK))
    }
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
    );
    damage
}

/// The two frames' damage: the orb's old box united with its new one, which is what a
/// geometry-only plan produces for a move.
fn orb_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(ORB_X)
            .y(ORB_Y)
            .width(ORB + STEP)
            .height(ORB)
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

/// Base (white, plus the orb) in one chunk, the sampling card in the next, so the card is a
/// layer whose composite reads the backdrop the orb is drawn into.
fn scene(orb_x: f32) -> Scene {
    let mut scene = Scene::new();
    let mut base = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    base.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        0xFFFFFF,
    ));
    base.push(solid(
        ResolvedRect::builder()
            .x(orb_x)
            .y(ORB_Y)
            .width(ORB)
            .height(ORB)
            .build(),
        0x000000,
    ));
    scene.push_chunk(base);

    let card = ResolvedRect::builder()
        .x(CARD.0)
        .y(CARD.1)
        .width(CARD.2)
        .height(CARD.3)
        .build();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(LookRight)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card, 0x000000));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn paint(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(0xFFFFFF), damage)
        .expect("render");
    readback.readback_rgba8(&renderer.gpu()).expect("readback")
}

fn fresh() -> (WgpuRenderer, ReadbackBuffer) {
    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless gpu");
    (WgpuRenderer::new(gpu), ReadbackBuffer::new())
}

#[test]
fn a_damaged_frame_equals_a_full_redraw() {
    let (mut damaged, mut damaged_rb) = fresh();
    paint(&mut damaged, &mut damaged_rb, &scene(ORB_X), &full_damage());
    let partial = paint(
        &mut damaged,
        &mut damaged_rb,
        &scene(ORB_X + STEP),
        &orb_damage(),
    );

    let (mut reference, mut reference_rb) = fresh();
    let full = paint(
        &mut reference,
        &mut reference_rb,
        &scene(ORB_X + STEP),
        &full_damage(),
    );

    let mut differing = 0usize;
    let mut worst = (0i32, 0usize, 0usize);
    for y in 0..H as usize {
        for x in 0..W as usize {
            let at = (y * W as usize + x) * 4;
            let a = &partial[at..at + 4];
            let b = &full[at..at + 4];
            if a != b {
                differing += 1;
                let delta = (0..4)
                    .map(|i| (b[i] as i32 - a[i] as i32).abs())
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
        "the orb's damage ({:?}) left {differing} px of the frame stale; worst at ({}, {}) \\
         differs by {} codes -- the card samples {} px beyond its box, so its columns must be \\
         damaged too",
        orb_damage().rects(),
        worst.1,
        worst.2,
        worst.0,
        LOOK
    );
}

/// The control for the test above: the card must *actually* display backdrop from outside its
/// own box, otherwise a frame that never repaints it would still compare equal.
///
/// The card's column `x` samples column `x + LOOK`, so the orb — drawn at `ORB_X..ORB_X + ORB`,
/// entirely outside the card's right edge at 280 — is visible in the card's columns
/// `ORB_X - LOOK ..`. Those columns are outside the orb's damage, which is the whole point.
#[test]
fn the_card_displays_backdrop_from_outside_its_box() {
    let (mut first, mut first_rb) = fresh();
    let a = paint(&mut first, &mut first_rb, &scene(ORB_X), &full_damage());
    let (mut second, mut second_rb) = fresh();
    let b = paint(
        &mut second,
        &mut second_rb,
        &scene(ORB_X + STEP),
        &full_damage(),
    );

    let xs = (ORB_X - LOOK) as usize..(ORB_X + ORB - LOOK) as usize;
    let ys = ORB_Y as usize..(ORB_Y + ORB) as usize;
    let mut differing = 0usize;
    for y in ys {
        for x in xs.clone() {
            let at = (y * W as usize + x) * 4;
            if a[at..at + 4] != b[at..at + 4] {
                differing += 1;
            }
        }
    }
    assert!(
        differing > 0,
        "the card never displayed the orb at x = {ORB_X}, so the sampling dependency this \
         probe exists to guard is not being exercised; the tap is {LOOK} px to the right of \
         each fragment and the card ends at {}",
        CARD.0 + CARD.2
    );
}
