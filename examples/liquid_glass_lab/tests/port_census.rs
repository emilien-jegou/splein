// Responsibility: Asserts what the shipped ports become once the real scheduler runs them.

//! `port_declarations.rs` asks each lab what it declares, and `pass_lists.rs` runs §3's rows
//! through the scheduler as doubles. Neither watches the engine schedule a *shipped* port, so
//! this one does: it renders one frame per port with plan recording on and reads the census back.
//!
//! What it pins is the claim §3 makes about *draws*: each port is one composite pass, so the
//! composite phase of a frame containing it is exactly one group. A port that started isolating,
//! or a scheduler that split a group where nothing asked it to, changes that number. The frame's
//! other nodes -- the card's own face, its capture -- are deliberately not part of the claim, and
//! the second test separates them.

use liquid_glass_lab::labs::{LabAndroid, LabKit, LabMac26, LabMac27};
use riode::foundation::{Chain, Color, LayerPaint, Pass, Point, ResolvedRect};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{PlanCensus, WgpuContext, WgpuRenderer};

const W: u32 = 320;
const H: u32 = 200;

fn card(pass: Box<dyn Pass>) -> Scene {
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
    let rect = ResolvedRect::builder()
        .x(40.0)
        .y(30.0)
        .width(200.0)
        .height(120.0)
        .build();
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFFFFFF).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect,
        extent: rect,
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![pass])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(0x000000).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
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

/// Renders one frame of `scene` with recording on and returns the census.
fn census_of(pass: Box<dyn Pass>) -> Option<PlanCensus> {
    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless gpu");
    let mut renderer = WgpuRenderer::new(gpu);
    renderer.set_plan_recording(true);
    renderer
        .render_scene_offscreen(&card(pass), Color::hex(0x101010), &full_damage())
        .expect("render");
    renderer.last_census()
}

#[test]
fn a_shipped_port_is_one_draw_and_one_authored_pass() {
    for (name, census) in [
        ("android", census_of(Box::new(LabAndroid::new()))),
        ("kit", census_of(Box::new(LabKit::new()))),
        ("rn26", census_of(Box::new(LabMac26::new()))),
        ("rn27", census_of(Box::new(LabMac27::new()))),
    ] {
        let census = census.unwrap_or_else(|| panic!("{name}: recording produced no census"));
        assert_eq!(
            census.groups[2], 1,
            "{name}: the composite phase must fuse into one group; {} means a boundary nothing \
             asked for (census {census:?})",
            census.groups[2]
        );
        assert!(
            census.nodes >= 1,
            "{name}: the frame drew nothing (census {census:?})"
        );
    }
}

/// A blurred backdrop costs engine nodes that no port authored, and the census separates them
/// from passes: Android's lens asks for radius 0 (its lab demonstrates the reference's
/// `blurRadiusDp == 0` path), so it gets the snapshot and no levels, while RN 26's frost gets the
/// snapshot plus one node per level built. Same one authored pass in both frames.
#[test]
fn a_capture_chain_costs_nodes_and_no_extra_pass() {
    let android = census_of(Box::new(LabAndroid::new())).expect("census");
    let frosted = census_of(Box::new(LabMac26::new())).expect("census");
    assert!(
        frosted.nodes > android.nodes,
        "a sigma-0 lens and a frosted one should differ by the chain's levels: \
         android {android:?}, rn26 {frosted:?}"
    );
    assert_eq!(
        frosted.passes, android.passes,
        "building a chain adds nodes, not authored passes: android {android:?}, rn26 {frosted:?}"
    );
    assert!(
        frosted.transient_bytes >= android.transient_bytes,
        "a deeper chain cannot be booked as less memory: android {android:?}, rn26 {frosted:?}"
    );
}
