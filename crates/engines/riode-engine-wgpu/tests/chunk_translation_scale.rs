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
use riode_core::foundation::path::{PathData, Segment};
use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The chunk's box, in logical px, and how far it moves between the two frames.
const BOX: (f32, f32, f32, f32) = (10.0, 10.0, 20.0, 20.0);
const STEP: f32 = 1.0;
/// A device pixel per logical px above one, so a logical shift and a device shift are different
/// numbers and the arithmetic has to name which one it is.
const SCALE: f32 = 2.0;

fn at(x: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(BOX.1)
        .width(BOX.2)
        .height(BOX.3)
        .build()
}

/// One chunk, placed at `x`, holding `boxes` solid boxes drawn in the chunk's own space.
fn scene_with(x: f32, boxes: usize) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(at(x), Point::new(x, BOX.1));
    for i in 0..boxes {
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::builder()
                .x(i as f32 * 3.0)
                .y(0.0)
                .width(BOX.2)
                .height(BOX.3)
                .build(),
            extent: ResolvedRect::builder()
                .x(i as f32 * 3.0)
                .y(0.0)
                .width(BOX.2)
                .height(BOX.3)
                .build(),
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
    let full = paint(
        &mut reference,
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
        "{} px differ from a full redraw, first at {:?}. The chunk moved {STEP} logical px at scale \
         {SCALE}; a translation applied to device-space geometry without scaling lands it \
         ({SCALE} − 1) × {STEP} px short",
        differing.len(),
        differing.first()
    );
}

/// A chunk of `paths` triangles: primitive geometry, which a replay copies vertex by vertex.
fn scene_with_paths(x: f32, paths: usize) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(at(x), Point::new(x, BOX.1));
    for i in 0..paths {
        let ox = i as f32 * 3.0;
        chunk.push(SceneCommand::DrawPath {
            rect: ResolvedRect::builder()
                .x(ox)
                .y(0.0)
                .width(BOX.2)
                .height(BOX.3)
                .build(),
            path: std::sync::Arc::new(PathData {
                segments: vec![
                    Segment::MoveTo(ox, 0.0),
                    Segment::LineTo(ox + BOX.2, 0.0),
                    Segment::LineTo(ox, BOX.3),
                    Segment::Close,
                ],
            }),
            fill: Some(riode_core::foundation::Color::hex(0xFFFFFF)),
            stroke: None,
        });
    }
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

/// What a moved chunk's replay re-emits: the number R23 was waiting for.
///
/// Two shapes, and they are different costs. A **material-surface** chunk holds no vertices at all —
/// a surface is stamped from per-element uniforms at draw time — so a replay re-emits one *op* per
/// surface and copies nothing. A **primitive** chunk (here: triangles) holds its geometry, so a
/// replay copies every vertex and the buffer upload grows with the chunk.
///
/// Measured 2026-12-10, one logical px of movement at scale 2:
///
/// | chunk  | replay ops | replay vertices | uploaded |
/// |--------|-----------|-----------------|----------|
/// | 1  box | 1         | 0               | 144 B    |
/// | 8  box | 8         | 0               | 144 B    |
/// | 64 box | 64        | 0               | 144 B    |
/// | 1  tri | 1         | 3               | 208 B    |
/// | 8  tri | 1         | 24              | 704 B    |
/// | 64 tri | 1         | 192             | 4 736 B  |
///
/// So R23's premise ("a cache hit still costs CPU proportional to the chunk's vertices") is true for
/// primitives and *vacuous* for surfaces, which is the case that dominates op count. The price of a
/// translated replay is therefore a memcpy plus a buffer write, and `replay_vertices` — not
/// `chunk_cache_hits` — is the number a placement-as-draw-data change would drive to zero.
#[test]
fn a_moved_chunk_replay_re_emits_its_ops_and_its_vertices() {
    riode_engine_wgpu::set_encode_census_enabled(true);

    let surface_shape: Vec<(u64, u64, u64)> = [1usize, 8, 64]
        .into_iter()
        .map(|boxes| {
            let counters = replay_of(&scene_with(BOX.0, boxes), &scene_with(BOX.0 + STEP, boxes));
            (
                counters.replayed_ops.unwrap_or(0),
                counters.replayed_vertices.unwrap_or(0),
                counters.uploaded_bytes.unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(
        surface_shape,
        vec![(1, 0, 144), (8, 0, 144), (64, 0, 144)],
        "surfaces are stamped from uniforms, so a replay re-emits one op each and copies no vertex"
    );

    let primitive_shape: Vec<(u64, u64)> = [1usize, 8, 64]
        .into_iter()
        .map(|paths| {
            let counters = replay_of(
                &scene_with_paths(BOX.0, paths),
                &scene_with_paths(BOX.0 + STEP, paths),
            );
            (
                counters.replayed_vertices.unwrap_or(0),
                counters.uploaded_bytes.unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(
        primitive_shape,
        vec![(3, 208), (24, 704), (192, 4736)],
        "a primitive chunk's replay copies its geometry, three vertices per triangle"
    );
}

/// Frames `first` in full, then replays it one logical px along under damage that covers only the
/// move — a cache hit on a chunk that moved, which is the frame R23 is about.
fn replay_of(first: &Scene, second: &Scene) -> riode_core::runtime::RendererCounters {
    let (mut renderer, mut readback) = fresh();
    let _ = paint(&mut renderer, &mut readback, first, &full_damage());
    let moved = BOX.0 + STEP;
    let counters = paint_counted(&mut renderer, second, &move_damage(BOX.0, moved));
    assert!(
        counters.chunk_cache_hits.unwrap_or(0) > 0,
        "the second frame did not replay a retained chunk, so nothing was re-emitted to count"
    );
    counters
}
