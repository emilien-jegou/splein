// Responsibility: Proof that a cached chunk replays where a fresh bake of it would draw.

//! A translation-only chunk is stored relative to its base and shifted back on replay, so the same
//! entry can be reused while the chunk moves. The shift has to be in the same space as what it
//! shifts: the emitted vertices, layer regions and scissors are *device* px, while the base
//! translation is derived from layout, which is logical px. At a scale of 1 the two are the same
//! number, which is why every probe that runs at 1 is blind to it — at any other scale a moved
//! chunk lands `(scale − 1) × distance` away from where it belongs.
//!
//! The probe moves one chunk by one logical px, damages only the strip the move touched, and
//! compares against a full redraw of the same scene on a fresh renderer.

mod common;

use common::{full_damage, paint, paint_counted, renderer as fresh};
use riode::foundation::{LayerPaint, Point, ResolvedRect};
use riode::render::DamageRegion;
use riode::scene::command::SceneCommand;
use riode::scene::scene::Scene;
use riode_primitives::Fill;

/// The chunk's box, in logical px, and how far it moves between the two frames.
const BOX: (f32, f32, f32, f32) = (10.0, 10.0, 20.0, 20.0);
const STEP: f32 = 1.0;
/// A device pixel per logical px above one, so a logical shift and a device shift are different
/// numbers and the arithmetic has to name which one it is.
const SCALE: f32 = 2.0;

fn at(x: f32) -> ResolvedRect {
    ResolvedRect::new(x, BOX.1, BOX.2, BOX.3)
}

/// One chunk, placed at `x`, holding `boxes` solid boxes drawn in the chunk's own space.
fn scene_with(x: f32, boxes: usize) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(at(x), Point::new(x, BOX.1));
    for i in 0..boxes {
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::new(i as f32 * 3.0, 0.0, BOX.2, BOX.3),
            extent: ResolvedRect::new(i as f32 * 3.0, 0.0, BOX.2, BOX.3),
            paint: LayerPaint {
                surface: Some(Fill::solid(0xFFFFFF).into()),
                ..LayerPaint::default()
            },
        });
    }
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// The one-box scene every pixel probe uses.
fn scene(x: f32) -> Scene {
    scene_with(x, 1)
}

/// The two boxes the move touched: the only pixels damage can claim changed.
fn move_damage(from: f32, to: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(at(from));
    damage.push(at(to));
    damage
}

#[test]
fn a_moved_chunk_replays_where_a_fresh_bake_draws() {
    let (mut renderer, mut readback) = fresh();
    renderer.set_scale(SCALE);
    let _ = paint(&mut renderer, &mut readback, &scene(BOX.0), &full_damage());

    let moved = BOX.0 + STEP;
    let counters = paint_counted(&mut renderer, &scene(moved), &move_damage(BOX.0, moved));
    assert!(
        counters.chunk_cache_hits.unwrap_or(0) > 0,
        "the second frame did not replay a retained chunk, so this probe is not testing the \
         translation at all"
    );
    let partial = readback.readback_rgba8(renderer.gpu()).expect("readback");

    let (mut reference, mut reference_readback) = fresh();
    reference.set_scale(SCALE);
    let full = paint(&mut reference, &mut reference_readback, &scene(moved), &full_damage());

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
        "{} px differ from a full redraw, first at {:?}. The chunk moved {STEP} logical px at scale \
         {SCALE}; a translation applied to device-space geometry without scaling lands it \
         ({SCALE} − 1) × {STEP} px short",
        differing.len(),
        differing.first()
    );
}
