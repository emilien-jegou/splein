// Responsibility: Proof that damage is tested against what a layer *reads*, not only what it owns.

//! A layer that samples the backdrop past its own box depends on texels it does not write. Damage
//! has to know that, or the layer is never selected when the only thing that changed is the band it
//! mirrors: the card keeps last frame's band and the change is invisible inside the card.
//!
//! `damage_content_reach` covers the same property from the other side — a reader of its *own*
//! content — and both its chunks span the whole surface, so neither chunk's bounds can be the
//! reason a repaint happened. This file gives each node the chunk it really gets, which is the only
//! arrangement in which `chunk.bounds` differs from what the chunk reads.

mod common;

use common::{full_damage, look_right, paint, pixel, renderer as fresh};
use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The card, in logical px. It mirrors the backdrop 40 px to its right, so it displays the band
/// immediately right of its own box.
const CARD: (f32, f32, f32, f32) = (100.0, 60.0, 120.0, 80.0);
/// The dot the card mirrors, at rest. It sits 20 px right of the card's edge — inside the reach, and
/// outside every rect the card owns.
const DOT: (f32, f32, f32, f32) = (240.0, 80.0, 12.0, 20.0);
/// How far the dot moves between the two frames, in logical px.
const STEP: f32 = 6.0;

fn card() -> ResolvedRect {
    ResolvedRect::builder()
        .x(CARD.0)
        .y(CARD.1)
        .width(CARD.2)
        .height(CARD.3)
        .build()
}

fn dot(at: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(at)
        .y(DOT.1)
        .width(DOT.2)
        .height(DOT.3)
        .build()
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

/// A flat background, a card that mirrors the band to its right, and a dot standing in that band.
/// Each node gets its own chunk, so a chunk's bounds is the node it holds.
fn scene(dot_at: f32) -> Scene {
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(common::WIDTH as f32)
        .height(common::HEIGHT as f32)
        .build();
    let mut scene = Scene::new();

    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0xFFFFFF));
    scene.push_chunk(base);

    // The dot paints first: a layer's capture is a copy of the target as the layer opens, so the
    // band the card mirrors has to be under it.
    let mut dot_chunk = scene.new_chunk(dot(dot_at), Point::ZERO);
    dot_chunk.push(solid(dot(dot_at), 0xFF0000));
    dot_chunk.fresh = false;
    scene.push_chunk(dot_chunk);

    let mut chunk = scene.new_chunk(card(), Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card(),
        extent: card(),
        paint: LayerPaint {
            composite: Some(look_right()),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(card(), 0x000000));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    chunk.fresh = false;
    scene.push_chunk(chunk);

    scene
}

/// Every rect the two positions of the dot cover: the only pixels that changed.
fn dot_damage(from: f32, to: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(dot(from));
    damage.push(dot(to));
    damage
}

#[test]
fn a_change_in_the_band_a_layer_samples_repaints_the_layer() {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &scene(DOT.0), &full_damage());

    // The card mirrors its band, so the dot is what the card's own right-hand columns show.
    let mirrored = pixel(
        &readback.readback_rgba8(renderer.gpu()).expect("readback"),
        200,
        90,
    );
    assert!(
        mirrored[0] > 200 && mirrored[1] < 60,
        "the card at (200, 90) shows {mirrored:?}, not the dot it mirrors: the fixture is not \
         reading what it claims to"
    );

    // Now the dot moves, inside the band and outside every rect the card owns. Damage says only
    // the dot's own pixels changed.
    let moved = DOT.0 + STEP;
    let partial = paint(
        &mut renderer,
        &mut readback,
        &scene(moved),
        &dot_damage(DOT.0, moved),
    );

    // The same scene painted whole, on a fresh renderer, is the answer the partial frame owes.
    let (mut reference_renderer, mut reference_readback) = fresh();
    let full = paint(
        &mut reference_renderer,
        &mut reference_readback,
        &scene(moved),
        &full_damage(),
    );

    let mut differing = Vec::new();
    for y in 0..common::HEIGHT as usize {
        for x in 0..common::WIDTH as usize {
            let at = (y * common::WIDTH as usize + x) * 4;
            if partial[at..at + 4] != full[at..at + 4] {
                differing.push((x, y));
            }
        }
    }
    assert!(
        differing.is_empty(),
        "{} px differ from a full redraw, first at {:?}. The dot moved {} px inside the band the \
         card samples; the card's own box never moved, so a damage test that asks what the chunk \
         *owns* never selects it and its mirrored band goes stale",
        differing.len(),
        differing.first(),
        STEP
    );
}
