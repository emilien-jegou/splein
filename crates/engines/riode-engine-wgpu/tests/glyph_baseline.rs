// Responsibility: The Phase 0 glyph baseline — what a frame of text costs the glyph stack.
//
// `roadmap/architecture-text.md` Phase 0 asks for a written baseline before any glyph mode is
// designed, because Phase 2 ("resident glyph fast path") is conditional on it: "proceed only if the
// baseline shows material emitted-glyph work on frames that miss chunk replay". This is that
// measurement, and it is the whole of it — no raster keys, no quantization, no capacity policy is
// touched here.
//
// Three arms, because they are the three shapes the phases turn on:
//
// - `labels` — many small runs, the ordinary coverage path. Chunk replay hits, so the question is
//   whether anything reaches the glyph stack at all on a damage-only frame.
// - `display` — a few large glyphs. Same volume, far more outline per glyph, which is what a
//   path/DF mode would aim at.
// - `churn` — the same volume, but every glyph moves a subpixel phase each frame, so no bitmap in
//   the cache survives and the atlas takes inserts. This is the arm that can reach a repack.
//
// What this harness does *not* measure, said out loud so the roadmap does not inherit the gap as an
// assumption: colour glyphs (no representation exists — `raster.rs` throws the payload away, so
// there is nothing to measure yet), text effects (the shadow stage is a separate target pool), and
// low-capability GPUs (a headless software adapter is the only device available here).

use riode_core::foundation::{Color, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::runtime::{Marker, MarkerSamples, RendererCounters};
use riode_core::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneCommand;

mod common;

use common::{paint_counted, renderer_at};

const WIDTH: u32 = 900;
const HEIGHT: u32 = 600;

/// The bundled variable Inter, which is what the elements crate shapes against.
const FONT: &[u8] = include_bytes!("../../../primitives/assets/inter-var.ttf");

fn font() -> FontRef {
    FontRef::from(std::sync::Arc::new(FontData::new(
        "Inter",
        std::sync::Arc::new(FONT.to_vec()),
        0,
    )))
}

/// Glyph ids for `text` in the bundled font, so the probe names characters rather than ids.
fn glyph_ids(text: &str) -> Vec<u32> {
    let face = swash::FontRef::from_index(FONT, 0).expect("Inter parses");
    let charmap = face.charmap();
    text.chars().map(|c| u32::from(charmap.map(c))).collect()
}

/// One run of `lines` lines, `size` px, `glyphs_per_line` glyphs, at `phase`.
///
/// `phase` shifts every pen position by that fraction of a pixel, which is what makes the `churn`
/// arm churn: the cache key carries the subpixel phase, so a moving pen is a different key.
fn run(size: f32, lines: usize, glyphs_per_line: usize, phase: f32) -> GlyphRun {
    let ids = glyph_ids("abcdefghijklmnopqrstuvwxyz");
    let advance = size * 0.55;
    let line = GlyphLine {
        font_size: size,
        align_offset: 0.0,
        glyphs: (0..glyphs_per_line)
            .map(|i| GlyphPoint {
                id: ids[i % ids.len()],
                x: i as f32 * advance + phase,
                y: 0.0,
                font: 0,
                size,
            })
            .collect(),
    };
    GlyphRun {
        fonts: vec![font()],
        lines: (0..lines)
            .map(|row| {
                let mut line = line.clone();
                for glyph in &mut line.glyphs {
                    glyph.y = row as f32 * size * 1.4 + phase;
                }
                line
            })
            .collect(),
    }
}

/// A scene holding one chunk of `lines` at `origin`.
fn scene_of(run: &GlyphRun, origin: Point) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(origin.x)
            .y(origin.y)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawGlyphs {
        origin,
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

/// The damage a damage-only frame carries: one small rect, so the chunk is *selected* but its
/// content is unchanged — the frame the phase 2 gate is about.
fn sliver() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(8.0)
            .height(8.0)
            .build(),
    );
    damage
}

fn print(label: &str, counters: &RendererCounters, samples: MarkerSamples) {
    let glyph = counters
        .glyph
        .expect("the wgpu backend reports glyph counters");
    let raster_ns = samples.duration_ns(Marker::GlyphRaster).unwrap_or(0);
    println!(
        "{label:<22} ops={:<6} verts={:<6} chunk={}h/{}m  bitmap={}h/{}m ({} entries, {} B, {} evicted)  atlas={}h/{}i ({} slots, {} pages, {} repack, {} B)  glyph-path={} calls {} ns",
        counters.scene_ops.unwrap_or(0),
        counters.glyph_vertices.unwrap_or(0),
        counters.chunk_cache_hits.unwrap_or(0),
        counters.chunk_cache_misses.unwrap_or(0),
        glyph.bitmap_hits,
        glyph.bitmap_misses,
        glyph.bitmap_entries,
        glyph.bitmap_bytes,
        glyph.bitmap_evictions,
        glyph.atlas_hits,
        glyph.atlas_inserts,
        glyph.atlas_entries,
        glyph.atlas_pages,
        glyph.atlas_repacks,
        glyph.atlas_upload_bytes,
        samples.calls(Marker::GlyphRaster),
        raster_ns,
    );
}

/// Renders one arm for `frames` frames and reports the first (cold) and a steady frame.
///
/// `churn` re-shapes the run every frame with a new subpixel phase; otherwise the run is built once,
/// which is what the compile pass does for unchanged text.
fn arm(name: &str, size: f32, lines: usize, per_line: usize, churn: bool) {
    riode_core::runtime::set_demanded_markers(&[Marker::GlyphRaster]);
    let (mut renderer, _readback) = renderer_at(WIDTH, HEIGHT);
    // A settled arm builds its scene once, which is what the compile pass does for unchanged text:
    // the chunk is replayed, not rebuilt. A churn arm cannot — a new phase is new content.
    let settled = scene_of(&run(size, lines, per_line, 0.0), Point::ZERO);
    let mut first = None;
    let mut last = None;
    for frame in 0..24 {
        // Continuous, not a 4-step cycle: a cycle reaches a steady state after four frames and
        // stops being a churning set.
        let phase = if churn { frame as f32 * 0.25 } else { 0.0 };
        let built;
        let scene = if churn {
            built = scene_of(&run(size, lines, per_line, phase), Point::ZERO);
            &built
        } else {
            &settled
        };
        let damage = if frame == 0 { full() } else { sliver() };
        let counters = paint_counted(&mut renderer, scene, &damage);
        let samples = riode_core::runtime::take_semantic_marker_samples();
        if frame == 0 {
            first = Some((counters, samples));
        }
        if frame == 23 {
            last = Some((counters, samples));
        }
    }
    println!(
        "-- arm: {name} ({lines} lines x {per_line} glyphs at {size} px{})",
        if churn { ", churning" } else { "" }
    );
    let (counters, samples) = first.expect("first frame");
    print("  frame 0 (full)", &counters, samples);
    let (counters, samples) = last.expect("last frame");
    print("  steady (damage)", &counters, samples);
}

#[test]
fn the_glyph_baseline() {
    arm("labels", 13.0, 12, 40, false);
    arm("display", 48.0, 3, 10, false);
    arm("churn", 13.0, 12, 40, true);
}
