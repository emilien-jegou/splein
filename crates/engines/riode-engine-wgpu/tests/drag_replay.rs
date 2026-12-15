//! What a chunk replay is worth while a drag is engaged.
//!
//! `animation-engine.md` asks for two numbers before anything is built on them: the hit rate of the
//! chunk replay during a translating-only drag, and what a replayed frame costs against a frame
//! that re-renders the same subtree. Both are measurable without a window, which is why this file
//! exists rather than a demo.
//!
//! The fixture is the case the cache is built for: one chunk whose commands are **identical every
//! frame** and whose whole difference is its origin, i.e. `chunk_translation` is `Some` and the key
//! normalises the translation out. A drag whose content is re-laid out would be a miss by
//! construction, so it would measure nothing about replay.
//!
//! Two arms, one process: the default renderer, and `RenderOptions::reference`, which every frame
//! repaints in full and replays no chunk. The difference between them is the price of the reuse
//! decision, measured on the same fixture rather than across two runs of a benchmark.
//!
//! Nothing here asserts a budget. The numbers are the output.

mod common;

use common::{renderer_at_with, HEIGHT, WIDTH};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::runtime::RendererCounters;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{EncodeCensus, RenderOptions, WgpuRenderer};
use riode_primitives::Fill;

/// How far the subtree moves per frame. Small enough that a pan crosses a good part of the surface
/// across the measured frames without leaving it.
const STEP: f32 = 3.0;
/// Frames measured, after warm-up has paid for the caches and the pipelines.
const FRAMES: usize = 60;
const WARMUP: usize = 4;
/// The dragged box, in its own (chunk-local) space.
const PANEL: (f32, f32) = (80.0, 60.0);

fn panel_at(offset: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(20.0 + offset)
        .y(40.0)
        .width(PANEL.0)
        .height(PANEL.1)
        .build()
}

/// The bands' paints, built once.
///
/// Handed in rather than rebuilt per frame because `hash_commands` hashes a `Chain` by its
/// allocation, not by its contents: a paint rebuilt each frame would give the chunk a new content
/// hash and the cache would miss forever, for a reason that has nothing to do with the drag. A real
/// drag re-emits the paint the tree already holds, which is the same handle every frame.
fn bands(count: u32) -> Vec<LayerPaint> {
    (0..count)
        .map(|band| LayerPaint {
            surface: Some(Fill::solid(Color::hex(0x3050A0 + (band % 8) * 0x101010)).into()),
            ..LayerPaint::default()
        })
        .collect()
}

/// The same count of bands, all sharing one paint.
///
/// Beside the distinct-paint arm it separates "the encode slice is a cost per band" from "per
/// distinct material". Measured, it is the former: an identical paint merges nothing, because every
/// band still carries its own geometry uniforms, so `merged` is zero in both arms. That matters for
/// the item this exists to cost — a culling pass shrinks the slice in proportion to the *bands* it
/// drops, not the paints they share.
fn one_band() -> Vec<LayerPaint> {
    let only = bands(1);
    vec![only[0].clone(); 200]
}

/// The dragged subtree: five bands, the same commands every frame, the origin as the only
/// difference.
fn dragged(offset: f32, paints: &[LayerPaint]) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::new(offset, 0.0),
    );
    let pitch = PANEL.1 / paints.len() as f32;
    for (band, paint) in paints.iter().enumerate() {
        let rect = ResolvedRect::builder()
            .x(4.0)
            .y(4.0 + band as f32 * pitch)
            .width(PANEL.0 - 8.0)
            .height(pitch * 0.8)
            .build();
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: paint.clone(),
        });
    }
    scene.push_chunk(chunk);
    scene
}

/// What the drag touched: where the panel was and where it is now. A frame that repaints only one
/// of them leaves a trail behind the box.
fn dragged_damage(offset: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(panel_at(offset - STEP));
    damage.push(panel_at(offset));
    damage
}

#[derive(Default)]
struct Arm {
    hits: u64,
    misses: u64,
    scene_build_ns: u64,
    encode_ns: u64,
    /// Draws the frame issued, and how many the plan absorbed. The encode slice is a cost per
    /// *draw*, and a draw is only separate from its neighbour when the two carry different
    /// materials — so a fixture whose bands each have their own paint measures the worst case and
    /// must say so.
    draws: u64,
    merged: u64,
    frames: u64,
}

impl Arm {
    fn add(&mut self, counters: &RendererCounters, census: Option<&EncodeCensus>) {
        self.hits += counters.chunk_cache_hits.unwrap_or(0);
        self.misses += counters.chunk_cache_misses.unwrap_or(0);
        self.scene_build_ns += counters.scene_build_ns.unwrap_or(0);
        self.encode_ns += counters.encode_submit_cpu_ns.unwrap_or(0);
        if let Some(census) = census {
            self.draws += u64::from(census.draws);
            self.merged += u64::from(census.merged);
        }
        self.frames += 1;
    }

    fn mean(&self, total: u64) -> f64 {
        total as f64 / self.frames.max(1) as f64
    }

    fn hit_rate(&self) -> f64 {
        let chunks = self.hits + self.misses;
        if chunks == 0 {
            0.0
        } else {
            self.hits as f64 / chunks as f64
        }
    }
}

/// Drags the panel across `FRAMES` frames on one renderer and returns what the frames cost.
fn drag(renderer: &mut WgpuRenderer, paints: &[LayerPaint]) -> Arm {
    let mut arm = Arm::default();
    for frame in 0..WARMUP + FRAMES {
        let offset = frame as f32 * STEP;
        let scene = dragged(offset, paints);
        let counters = renderer
            .render_scene_offscreen_counted(&scene, Color::hex(0x1C1C1C), &dragged_damage(offset))
            .expect("render");
        if frame >= WARMUP {
            arm.add(&counters, renderer.last_encode_census().as_ref());
        }
    }
    arm
}

fn report(subtree: &str, arm: &str, data: &Arm) {
    println!(
        "{subtree:<10} {arm:<11} {:>8.1} % {:>10.1} {:>9.1} {:>8.1} {:>7.1}",
        data.hit_rate() * 100.0,
        data.mean(data.scene_build_ns) / 1000.0,
        data.mean(data.encode_ns) / 1000.0,
        data.mean(data.draws),
        data.mean(data.merged),
    );
}

#[test]
fn a_translating_drag_replays_its_chunk() {
    riode_core::runtime::set_renderer_timing_enabled(true);
    riode_engine_wgpu::set_encode_census_enabled(true);
    let mut reuse = renderer_at_with(WIDTH, HEIGHT, RenderOptions::default()).0;
    // Two subtrees, because the answer is not one number: five draws are cheap to recompute and a
    // repaint clip is not free to apply, so the crossing between "replay wins" and "re-emit wins"
    // is the finding, not either side of it.
    let mut reference = renderer_at_with(
        WIDTH,
        HEIGHT,
        RenderOptions {
            reference: true,
            ..RenderOptions::default()
        },
    )
    .0;

    println!("\n=== drag replay: replay vs re-render ({FRAMES} frames, {WIDTH}x{HEIGHT}) ===");
    println!("subtree    arm         hit rate  build us/f  encode us/f  draws/f  merged/f");
    let cases: [(&str, Vec<LayerPaint>); 3] = [
        ("5 bands", bands(5)),
        ("200 bands", bands(200)),
        ("200 shared", one_band()),
    ];
    for (name, paints) in cases {
        let paints = &paints;
        let replayed = drag(&mut reuse, paints);
        let rerendered = drag(&mut reference, paints);
        report(name, "reuse", &replayed);
        report(name, "reference", &rerendered);

        assert_eq!(
            (replayed.frames, rerendered.frames),
            (FRAMES as u64, FRAMES as u64),
            "{name}: both arms measured the same frames"
        );
        assert!(
            replayed.hit_rate() > 0.9,
            "{name}: a translate-only drag should be a hit on every frame after warm-up, not {:.1} %",
            replayed.hit_rate() * 100.0
        );
        assert_eq!(
            rerendered.hits, 0,
            "{name}: the reference arm replayed a chunk, so it is not the no-reuse arm"
        );
        assert!(
            replayed.scene_build_ns > 0,
            "{name}: renderer timings were not collected, so this run measured nothing"
        );
    }
}
