// Responsibility: What the current code does to a glyph raster under each kind of scene transform.
//
// `roadmap/architecture-text.md` Phase 5 must "state expected behavior separately for translation,
// device scale, uniform scale, non-uniform scale, rotation, shear and perspective" and its gate is
// a human review across that matrix. This is the input to that review: for each transform, whether
// the glyph stack re-rasterizes or stretches the raster it already has.
//
// The claim under test (the item's `Why`) is that scene transforms move quad geometry while the
// raster scale comes from device density × render scale — so a uniformly scaled run stretches a
// device-scale raster instead of rasterizing at the scaled size. If that holds, a transform arm
// re-lowers its chunk (the transform is in the chunk key, not the glyph key) and performs **zero**
// rasterizations, reusing the identity arm's bitmaps.

use riode_core::foundation::{Color, Point, ResolvedRect, Transform};
use riode_core::render::DamageRegion;
use riode_core::runtime::{Marker, MarkerSamples, RendererCounters};
use riode_core::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneCommand;

mod common;

use common::{paint_counted, renderer_at};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 240;
const SIZE: f32 = 16.0;
const FONT: &[u8] = include_bytes!("../../../primitives/assets/inter-var.ttf");

/// The same run with every pen on an integer boundary: advance 10 px and an integer origin, so a
/// 2x placement keeps every fraction at zero and *nothing* about the phase changes.
fn integer_run() -> GlyphRun {
    let mut run = run();
    run.lines[0]
        .glyphs
        .iter_mut()
        .enumerate()
        .for_each(|(i, glyph)| {
            glyph.x = i as f32 * 10.0;
        });
    run
}

fn run() -> GlyphRun {
    let face = swash::FontRef::from_index(FONT, 0).expect("Inter parses");
    let charmap = face.charmap();
    let ids: Vec<u32> = "Hamburgefonstiv"
        .chars()
        .map(|c| u32::from(charmap.map(c)))
        .collect();
    let fonts = vec![FontRef::from(std::sync::Arc::new(FontData::new(
        "Inter",
        std::sync::Arc::new(FONT.to_vec()),
        0,
    )))];
    GlyphRun {
        fonts,
        lines: vec![GlyphLine {
            font_size: SIZE,
            align_offset: 0.0,
            glyphs: ids
                .iter()
                .enumerate()
                .map(|(i, id)| GlyphPoint {
                    id: *id,
                    x: i as f32 * SIZE * 0.6,
                    y: 0.0,
                    font: 0,
                    size: SIZE,
                })
                .collect(),
        }],
    }
}

/// The run drawn once, under `placement`.
fn scene_of(run: &GlyphRun, placement: Transform) -> Scene {
    let mut scene = Scene::new();
    let bounds = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(bounds, Point::ZERO);
    chunk.placement = placement;
    chunk.push(SceneCommand::DrawGlyphs {
        origin: Point::new(20.0, 60.0),
        run: std::sync::Arc::new(run.clone()),
        color: Color::hex(0xF0F0F0),
        shadow: None,
    });
    scene.push_chunk(chunk);
    scene
}

fn full() -> DamageRegion {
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

/// Warm the renderer with the identity placement, then draw the same run under `placement`.
///
/// The second frame is the measurement: same glyphs, same size, same device scale, one different
/// transform. Anything the glyph stack re-does there is the transform's doing.
fn case(name: &str, placement: Transform) {
    case_with(name, &run(), placement);
}

fn case_with(name: &str, steady: &GlyphRun, placement: Transform) {
    riode_core::runtime::set_demanded_markers(&[Marker::GlyphRaster]);
    let (mut renderer, _readback) = renderer_at(WIDTH, HEIGHT);
    paint_counted(
        &mut renderer,
        &scene_of(steady, Transform::IDENTITY),
        &full(),
    );
    let _ = riode_core::runtime::take_semantic_marker_samples();

    let counters: RendererCounters =
        paint_counted(&mut renderer, &scene_of(steady, placement), &full());
    let samples: MarkerSamples = riode_core::runtime::take_semantic_marker_samples();
    let glyph = counters.glyph.expect("glyph counters");
    println!(
        "{name:<22} raster={} calls {} ns  bitmap={} entries {} B  atlas={} inserts  glyph verts={}  chunk={}h/{}m  a={:.3} b={:.3} c={:.3} d={:.3}",
        samples.calls(Marker::GlyphRaster),
        samples.duration_ns(Marker::GlyphRaster).unwrap_or(0),
        glyph.bitmap_entries,
        glyph.bitmap_bytes,
        glyph.atlas_inserts,
        counters.glyph_vertices.unwrap_or(0),
        counters.chunk_cache_hits.unwrap_or(0),
        counters.chunk_cache_misses.unwrap_or(0),
        placement.a,
        placement.b,
        placement.c,
        placement.d,
    );
}

#[test]
fn the_transform_matrix() {
    let identity = Transform::IDENTITY;
    case("identity", identity);
    case("translate(0.5)", Transform::from_translation(0.5, 0.5));
    case("uniform scale 2x", Transform::from_scale(2.0, 2.0));
    case("uniform scale 0.5x", Transform::from_scale(0.5, 0.5));
    case("non-uniform 2x/1x", Transform::from_scale(2.0, 1.0));
    case("rotate 15deg", Transform::from_rotation_degrees(15.0));
    case(
        "shear x 0.5",
        Transform {
            c: 0.5,
            ..Transform::IDENTITY
        },
    );
    // The proof, with the phase held still: integer pens mean a 2x placement changes nothing but
    // the quad geometry, so anything the glyph stack re-does here is the scale's doing.
    let integer = integer_run();
    case_with("integer pens", &integer, Transform::IDENTITY);
    case_with(
        "integer pens, 2x",
        &integer,
        Transform::from_scale(2.0, 2.0),
    );
    case_with(
        "integer pens, 0.5x",
        &integer,
        Transform::from_scale(0.5, 0.5),
    );
}
