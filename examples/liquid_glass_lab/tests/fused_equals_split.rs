// Responsibility: Proves fusion does not change the picture, by rendering the same chain both ways.

//! Fusion is an optimization, and the only honest way to claim it changes nothing is to turn it
//! off. `WgpuRenderer::set_reference_mode` is that switch: with it on, every pass of a chain
//! materialises through the scratch pair, and the two frames can be compared pixel by pixel. The
//! arm belongs to the renderer, so the two frames can even be rendered in one process without a
//! lock — nothing else in it can be flipped by this test.
//!
//! The chain used here is deliberately one that fuses today: two linear tints, no `Needs::isolate`
//! and no space change, so the scheduler has no reason to split them. The comparison therefore
//! exercises the real difference between "one draw carrying two passes" and "two draws, each
//! reading the half the previous one wrote" -- the ping-pong path nothing else in the suite
//! exercises on purpose.
//!
//! The card carries a **patch** as well as its face, and that is not decoration. The ping-pong
//! read maps a device position into the predecessor's texture; a face of one flat colour is
//! invariant under every such mapping, so a chain of flat tints compares clean however wrong the
//! mapping is. It was: the accumulated read divided by the frame's extent instead of the chain
//! target's, and 3310 px of a patched card came out wrong against a flat one that matched to the
//! last code. A gate on this path needs something in the frame that has a position.

use riode::foundation::{Chain, Color, Geo, LayerPaint, Pass, Point, ResolvedRect};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{PlanCensus, ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 240;
const H: u32 = 160;

/// Multiplies the fragment colour. Two of these fuse into one draw and split cleanly into two.
struct Tint([f32; 3]);

const TINT_WGSL: &str = r#"
// pass-uniforms: TintUniforms
struct TintUniforms {
    tint: vec4<f32>,
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: TintUniforms) {
    (*payload).color = (*payload).color * vec4<f32>(u.tint.rgb, 1.0);
}
"#;

impl Pass for Tint {
    fn body(&self) -> &'static str {
        TINT_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[..3].copy_from_slice(&self.0);
        lanes[3] = 1.0;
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

/// A card whose composite chain is two tints over a mid-grey face.
///
/// `patch` puts a second, smaller rectangle inside the card so the frame has a boundary the two
/// schedules have to agree on. See the module note: without it this test cannot fail.
fn scene(patch: bool) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        0xE08040,
    ));
    let card = ResolvedRect::builder()
        .x(30.0)
        .y(24.0)
        .width(160.0)
        .height(100.0)
        .build();
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![
                Box::new(Tint([0.9, 0.6, 0.4])),
                Box::new(Tint([0.5, 0.8, 1.0])),
            ])),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card, 0x808080));
    if patch {
        chunk.push(solid(
            ResolvedRect::builder()
                .x(40.0)
                .y(34.0)
                .width(40.0)
                .height(40.0)
                .build(),
            0x20E020,
        ));
    }
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// Renders the card and returns its pixels with the schedule that produced them.
fn render(reference: bool, patch: bool) -> (Vec<u8>, PlanCensus) {
    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless gpu");
    let mut renderer = WgpuRenderer::new(gpu);
    renderer.set_reference_mode(reference);
    renderer.set_plan_recording(true);
    let mut readback = ReadbackBuffer::new();
    renderer
        .render_scene_offscreen(&scene(patch), Color::hex(0x000000), &full_damage())
        .expect("render");
    let pixels = readback.readback_rgba8(&renderer.gpu()).expect("readback");
    let census = renderer.last_census().expect("census");
    (pixels, census)
}

#[test]
fn a_split_chain_draws_the_same_frame_as_a_fused_one() {
    let (fused, fused_census) = render(false, true);
    let (split, split_census) = render(true, true);

    // The comparison is only worth anything if the two frames were scheduled differently, so the
    // schedules are part of the assertion rather than an assumption about them.
    assert_eq!(
        fused_census.groups[2], 1,
        "the fused frame should be one composite draw: {fused_census:?}"
    );
    assert_eq!(
        split_census.groups[2], 2,
        "the split frame should be two composite draws: {split_census:?}"
    );

    let mut differing = 0usize;
    let mut worst = (0i32, 0usize, 0usize);
    for y in 0..H as usize {
        for x in 0..W as usize {
            let at = (y * W as usize + x) * 4;
            let delta = (0..4)
                .map(|i| (fused[at + i] as i32 - split[at + i] as i32).abs())
                .max()
                .unwrap_or(0);
            if delta > 2 {
                differing += 1;
            }
            if delta > worst.0 {
                worst = (delta, x, y);
            }
        }
    }
    assert!(
        differing == 0,
        "fusion changed {differing} px by more than two codes; worst at ({}, {}) differs by {} -- \
         a group boundary is supposed to be invisible",
        worst.1,
        worst.2,
        worst.0
    );
}

/// The switch has to actually split, or the test above proves nothing. A chain that fuses into
/// one draw has to report two groups with it on.
#[test]
fn the_switch_really_splits_the_chain() {
    use riode::foundation::LayerPaint;
    use riode_engine_wgpu::compose::{group_count, Fusion, GroupPhase};

    let paint = LayerPaint {
        composite: Some(Chain::from_boxes(vec![
            Box::new(Tint([0.9, 0.6, 0.4])),
            Box::new(Tint([0.5, 0.8, 1.0])),
        ])),
        ..LayerPaint::default()
    };
    assert_eq!(group_count(&paint, GroupPhase::Composite, Fusion::Fused), 1);
    let split = group_count(&paint, GroupPhase::Composite, Fusion::OnePerPass);
    assert_eq!(split, 2, "reference mode materialises every pass");
    assert_eq!(
        group_count(&paint, GroupPhase::Composite, Fusion::Fused),
        1,
        "and asking for one arm must not change the other"
    );
}
