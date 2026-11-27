// Responsibility: Proves fusion does not change the picture, by rendering the same chain both ways.

//! Fusion is an optimization, and the only honest way to claim it changes nothing is to turn it
//! off. `riode_primitives::force_one_group_per_pass` is that switch: with it on, every pass of a
//! chain materialises through the scratch pair, exactly as a reference renderer would, and the
//! two frames can be compared pixel by pixel.
//!
//! The chain used here is deliberately one that fuses today: two linear tints, no `Needs::isolate`
//! and no space change, so the scheduler has no reason to split them. The comparison therefore
//! exercises the real difference between "one draw carrying two passes" and "two draws, each
//! reading the half the previous one wrote" -- the ping-pong path nothing else in the suite
//! exercises on purpose.

use riode::foundation::{Chain, Color, DamageRegion, Geo, LayerPaint, Pass, Point, ResolvedRect};
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{PlanCensus, ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::{force_one_group_per_pass, Fill};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The partition switch is process-wide, so these two tests must not interleave: one enabling it
/// while the other renders would compare two frames of the same mode and pass for the wrong
/// reason.
fn switch_guard() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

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
    fn wgsl(&self) -> &'static str {
        TINT_WGSL
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        for (index, channel) in self.0.iter().enumerate() {
            buffer[index * 4..index * 4 + 4].copy_from_slice(&channel.to_ne_bytes());
        }
        buffer[12..16].copy_from_slice(&1.0f32.to_ne_bytes());
    }
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(0.0, 0.0, W as f32, H as f32));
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
fn scene() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(ResolvedRect::new(0.0, 0.0, W as f32, H as f32), Point::ZERO);
    chunk.push(solid(ResolvedRect::new(0.0, 0.0, W as f32, H as f32), 0xE08040));
    let card = ResolvedRect::new(30.0, 24.0, 160.0, 100.0);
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
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// Renders the card and returns its pixels with the schedule that produced them.
fn render() -> (Vec<u8>, PlanCensus) {
    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless gpu");
    let mut renderer = WgpuRenderer::new(gpu);
    renderer.set_plan_recording(true);
    let mut readback = ReadbackBuffer::new();
    renderer
        .render_scene_offscreen(&scene(), Color::hex(0x000000), &full_damage())
        .expect("render");
    let pixels = readback.readback_rgba8(&renderer.gpu()).expect("readback");
    let census = renderer.last_census().expect("census");
    (pixels, census)
}

#[test]
fn a_split_chain_draws_the_same_frame_as_a_fused_one() {
    let _guard = switch_guard();
    let (fused, fused_census) = render();
    force_one_group_per_pass(true);
    let (split, split_census) = render();
    force_one_group_per_pass(false);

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
    let _guard = switch_guard();
    use riode::foundation::LayerPaint;
    use riode_primitives::{group_count, GroupPhase};

    let paint = LayerPaint {
        composite: Some(Chain::from_boxes(vec![
            Box::new(Tint([0.9, 0.6, 0.4])),
            Box::new(Tint([0.5, 0.8, 1.0])),
        ])),
        ..LayerPaint::default()
    };
    assert_eq!(group_count(&paint, GroupPhase::Composite), 1);
    force_one_group_per_pass(true);
    let split = group_count(&paint, GroupPhase::Composite);
    force_one_group_per_pass(false);
    assert_eq!(split, 2, "reference mode materialises every pass");
    assert_eq!(
        group_count(&paint, GroupPhase::Composite),
        1,
        "and the switch has to restore the fused partition"
    );
}
