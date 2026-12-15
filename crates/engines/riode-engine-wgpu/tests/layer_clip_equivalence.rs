// Responsibility: Proof that a layer chunk repainted under a damage scissor matches a full redraw.

//! A chunk holding a layer used to be repainted whole, unclipped, whatever the layer read. The
//! refined rule (`reads_beyond_its_output`) clips a chunk whose layers read nothing outside the
//! fragment they write — and that is a claim about pixels, so it is checked in pixels: the same
//! final scene is reached by a narrow incremental frame and by a full redraw on a fresh renderer,
//! and the two must agree everywhere.
//!
//! The layers here are plain: every pass paints from its own uniforms, no reach, no capture read, no
//! sub-resolution target. Those three are exactly what the unit probes in
//! `renderer/scene_build/damage_tests.rs` exclude from the narrow arm, one at a time.

mod common;

use common::{full_damage, paint, paint_counted, renderer as fresh};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The isolated layer's box, and the box of the box inside it that changes between the two frames.
const LAYER: (f32, f32, f32, f32) = (80.0, 50.0, 120.0, 80.0);
const MARK: (f32, f32, f32, f32) = (100.0, 70.0, 20.0, 20.0);

fn rect(tuple: (f32, f32, f32, f32)) -> ResolvedRect {
    ResolvedRect::builder()
        .x(tuple.0)
        .y(tuple.1)
        .width(tuple.2)
        .height(tuple.3)
        .build()
}

fn solid(color: u32) -> LayerPaint {
    LayerPaint {
        surface: Some(Fill::solid(Color::hex(color)).into()),
        ..LayerPaint::default()
    }
}

/// One chunk covering the surface, holding one isolated layer: a static field and a small mark.
fn scene_with(mark: u32) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        rect((0.0, 0.0, common::WIDTH as f32, common::HEIGHT as f32)),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: rect(LAYER),
        extent: rect(LAYER),
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: rect(LAYER),
        extent: rect(LAYER),
        paint: solid(0x808080),
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: rect(MARK),
        extent: rect(MARK),
        paint: solid(mark),
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// The strip the changed mark touches: the only pixels damage can claim moved.
fn mark_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(rect(MARK));
    damage
}

#[test]
fn a_clipped_layer_repaint_matches_a_full_redraw() {
    let (mut renderer, mut readback) = fresh();
    let _ = paint(
        &mut renderer,
        &mut readback,
        &scene_with(0xFF0000),
        &full_damage(),
    );

    let counters = paint_counted(&mut renderer, &scene_with(0x00FF00), &mark_damage());
    assert!(
        counters.chunk_cache_hits.unwrap_or(0) > 0,
        "the second frame did not replay a retained chunk, so this probe is not testing the \
         clipped repaint at all"
    );
    let partial = readback.readback_rgba8(renderer.gpu()).expect("readback");

    let (mut reference, mut reference_readback) = fresh();
    let full = paint(
        &mut reference,
        &mut reference_readback,
        &scene_with(0x00FF00),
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
        "{} px differ from a full redraw, first at {:?}. The layer was replayed under the damage \
         scissor, so every fragment the composite wrote had to sample a texel this frame painted",
        differing.len(),
        differing.first()
    );
}

#[test]
fn the_clipped_repaint_keeps_what_is_outside_the_damage() {
    // The other half of the same claim: the narrowed repaint must not disturb the frame outside the
    // strip. A frame that clipped and then cleared too much would pass the test above and fail this.
    let (mut renderer, mut readback) = fresh();
    let first = paint(
        &mut renderer,
        &mut readback,
        &scene_with(0xFF0000),
        &full_damage(),
    );
    let second = paint(
        &mut renderer,
        &mut readback,
        &scene_with(0x00FF00),
        &mark_damage(),
    );

    let untouched = |x: usize, y: usize| {
        let at = (y * common::WIDTH as usize + x) * 4;
        first[at..at + 4] == second[at..at + 4]
    };
    // A corner of the frame, well away from both the layer and the damage.
    assert!(
        untouched(2, 2) && untouched(common::WIDTH as usize - 3, common::HEIGHT as usize - 3),
        "the clipped repaint changed pixels outside the damage"
    );
    // And inside the damage the mark did change, so the previous line is not vacuous.
    assert!(
        !untouched(
            (MARK.0 + MARK.2 / 2.0) as usize,
            (MARK.1 + MARK.3 / 2.0) as usize
        ),
        "the change inside the damage did not reach the frame"
    );
}
