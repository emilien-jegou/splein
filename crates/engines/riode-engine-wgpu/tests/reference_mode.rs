//! Reference mode is the arm every equivalence probe compares against, so it has to be a whole
//! rendering path that makes no claims: native resolution, no retained layer, no replayed chunk,
//! every pass materialised, every frame a full repaint.
//!
//! The arm is a value the context is built with (`RenderOptions { reference: true, .. }`), so this
//! probe states it and needs no environment variable and no binary of its own — and the rest of the
//! suite, which builds contexts with the defaults, keeps testing the optimized arm.

mod common;

use common::{full_damage, paint, pixel, renderer_with, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::RenderOptions;
use riode_primitives::{effects::Opacity, Fill};

// The scene deliberately holds no backdrop reader. An effect composite reports itself as
// covering the viewport, which widens the damage to the whole frame and would hide the difference
// between the two arms — a first version of this test had one and passed for that reason.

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

/// A base, a translucent card, and a small marker that moves.
fn scene(marker_x: f32) -> Scene {
    let mut scene = Scene::new();
    let mut base = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    base.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        0xFFFFFF,
    ));
    base.push(solid(
        ResolvedRect::builder()
            .x(marker_x)
            .y(20.0)
            .width(12.0)
            .height(12.0)
            .build(),
        0xFF8C00,
    ));
    scene.push_chunk(base);

    let card = ResolvedRect::builder()
        .x(60.0)
        .y(40.0)
        .width(160.0)
        .height(100.0)
        .build();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(2),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(Chain::from(Opacity::new(0.5))),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card, 0x204060));
    chunk.push(SceneCommand::EndLayer { id: LayerId(2) });
    scene.push_chunk(chunk);
    scene
}

fn tiny_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(10.0)
            .y(20.0)
            .width(14.0)
            .height(14.0)
            .build(),
    );
    damage
}

/// The reference arm, stated.
fn reference() -> RenderOptions {
    RenderOptions {
        reference: true,
        ..RenderOptions::default()
    }
}

#[test]
fn a_reference_frame_ignores_damage_and_matches_a_full_repaint() {
    let (mut painted, mut readback) = renderer_with(reference());
    paint(&mut painted, &mut readback, &scene(10.0), &full_damage());
    // The marker moves to x = 120, well outside the 14 px damage rect, and that rect is all the
    // frame is told about. A damage-respecting renderer would leave the old marker behind and
    // never draw the new one, which is exactly what this asserts does not happen.
    let partial = paint(&mut painted, &mut readback, &scene(120.0), &tiny_damage());

    let (mut fresh, mut fresh_rb) = renderer_with(reference());
    let full = paint(&mut fresh, &mut fresh_rb, &scene(120.0), &full_damage());

    let mut differing = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            if pixel(&partial, x, y) != pixel(&full, x, y) {
                differing += 1;
            }
        }
    }
    assert_eq!(
        differing, 0,
        "a reference frame told about a 14 px rect left {differing} px differing from a full \
         repaint, with the marker moved 110 px away: reference mode has to ignore the damage it \
         is given"
    );
}
