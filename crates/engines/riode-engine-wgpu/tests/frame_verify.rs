//! The oracle: render a frame as planned, render the same frame from scratch, compare.
//!
//! `source_coverage.rs` checks what it can check structurally, and says nothing about the frame
//! target, because whether an unpainted texel there is still correct is `DamagePlan`'s claim. This
//! settles the claim by rendering both arms, which is the only way to test the claim rather than
//! restate it — and it is what would have caught the damage regression on the frame it happened.
//!
//! Both tests move one marker and then verify a frame. The first hands the renderer a damage region
//! that does not cover the move; the second hands it one that does. The tool has to disagree with the
//! first and agree with the second, or it is not measuring anything: a checker that reports "equal"
//! for a frame that dropped a change is worse than no checker.

mod common;

use common::{look_right, paint, renderer as fresh, HEIGHT, WIDTH};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The marker, in logical px.
const MARKER: f32 = 24.0;
const MARKER_Y: f32 = 60.0;
/// Where it starts, and how far it travels. The step is larger than the marker so the old and new
/// positions do not touch: a union of the two rects has to be handed over for the frame to be right.
const START_X: f32 = 60.0;
const STEP: f32 = 120.0;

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

fn marker(x: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(MARKER_Y)
        .width(MARKER)
        .height(MARKER)
        .build()
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
    );
    damage
}

/// A card with a backdrop-sampling composite over a base and a marker: the arrangement whose inputs
/// cross chunk edges, so the frame target is read outside the repaint region by design.
fn scene(marker_x: f32) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0xFFFFFF));
    base.push(solid(marker(marker_x), 0x000000));
    scene.push_chunk(base);

    let card = ResolvedRect::builder()
        .x(140.0)
        .y(90.0)
        .width(120.0)
        .height(70.0)
        .build();
    let mut chunk = scene.new_chunk(card.union(&marker(marker_x)), Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(look_right()),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card, 0x203040));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// Establishes the frame the verification compares against: the marker at its starting place.
fn established() -> (
    riode_engine_wgpu::WgpuRenderer,
    riode_engine_wgpu::ReadbackBuffer,
) {
    let (mut renderer, mut readback) = fresh();
    paint(
        &mut renderer,
        &mut readback,
        &scene(START_X),
        &full_damage(),
    );
    (renderer, readback)
}

/// A damage region that covers where the marker was and not where it went: the frame repaints the
/// vacated cell and leaves the new one showing the old background.
fn stale_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(marker(START_X));
    damage
}

/// Both boxes, which is what a correct plan produces for a move.
fn complete_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(marker(START_X));
    damage.push(marker(START_X + STEP));
    damage
}

#[test]
fn the_oracle_sees_a_frame_that_missed_a_change() {
    let (mut renderer, _readback) = established();
    let verify = renderer
        .verify_frame(
            &scene(START_X + STEP),
            Color::hex(0xFFFFFF),
            &stale_damage(),
        )
        .expect("verify");

    assert!(
        verify.differing_px > 0,
        "the frame was told to repaint only where the marker was, so the pixels where it went must \
         differ from a full redraw; the oracle reported equality, which makes it useless as a check"
    );
    let region = verify.region.expect("a differing region");
    let moved_to = marker(START_X + STEP);
    let device = |x: f32| x;
    assert!(
        region.x <= device(moved_to.x) && region.x + region.width >= device(moved_to.x + MARKER),
        "the differing region {region:?} does not contain the marker's new box {moved_to:?}, so the \
         oracle is blaming the wrong area"
    );
}

#[test]
fn a_complete_damage_region_matches_a_full_redraw() {
    let (mut renderer, _readback) = established();
    let verify = renderer
        .verify_frame(
            &scene(START_X + STEP),
            Color::hex(0xFFFFFF),
            &complete_damage(),
        )
        .expect("verify");

    assert_eq!(
        verify.differing_px, 0,
        "a plan that covers both the vacated and the occupied box must equal a full redraw; {} px \
         differ, worst by {} codes, in {:?}. The card samples the backdrop outside its own box, so \
         it depends on the marker's new position too",
        verify.differing_px, verify.worst_delta, verify.region
    );
    assert_eq!(
        verify.full.frame_px, 0.0,
        "the from-scratch arm must leave nothing unread; {verify:?}"
    );
}
