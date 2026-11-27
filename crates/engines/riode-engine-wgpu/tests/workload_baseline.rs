//! The baseline the next workstream is judged against.
//!
//! Everything in Part II after verification is supposed to make a frame cheaper, and the two
//! regressions this project has already paid for came from guessing which part was expensive. This
//! file therefore does not assert a budget — it renders a representative scene, collects the counters
//! the renderer already reports, and prints them. Run it twice, once plain and once with
//! `RIODE_REFERENCE=1`, and the difference is the price of every reuse decision the engine makes.
//!
//! The scene is deliberately desktop-overlay-shaped rather than synthetic: a base, a dozen frosted
//! glass cards with a refraction lens (each one a capture plus a pyramid), half a dozen shadows (paint
//! outsets, no capture), and a marker that moves every frame so damage is partial.
//!
//! Read the numbers as: `scene_build` is CPU spent turning chunks into batches and vertices,
//! `upload` is CPU spent staging those vertices, `encode+submit` is CPU spent recording the frame up
//! to `queue.submit`. That last one includes whatever the driver does synchronously on submit — it is
//! not a pure CPU number, and the first run of this file showed exactly why that distinction matters:
//! twelve frosted cards cost ~0.93 ms each there and ~0.01 ms each in `scene_build`.
//!
//! Two dials, both from the environment: `RIODE_REFERENCE=1` renders the same workload with every
//! reuse switched off, and `RIODE_BENCH_CARDS=n` changes the number of glass cards so the per-card
//! slope can be separated from the fixed cost.

mod common;

use common::{renderer as fresh, HEIGHT, WIDTH};
use riode::foundation::{Chain, Color, DamageRegion, LayerPaint, Point, ResolvedRect};
use riode::runtime::RendererCounters;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_primitives::primitives::glass::{Glass, GlassBackend};
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::Fill;

/// Frames measured, after a warm-up pass so the first frame's pipeline isolation is not averaged in.
const FRAMES: usize = 40;
const WARMUP: usize = 4;
/// Cards in the glass grid. Overridable with `RIODE_BENCH_CARDS` so the cost can be seen scaling,
/// which is the difference between "glass is expensive" and "glass is expensive per card".
const COLUMNS: usize = 4;
const ROWS: usize = 3;
const CARD_W: f32 = 220.0;
const CARD_H: f32 = 96.0;
const GAP: f32 = 16.0;
/// The marker that moves, so the frame is partial.
const MARKER: f32 = 28.0;
const MARKER_Y: f32 = 12.0;
const STEP: f32 = 3.0;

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

fn cards() -> usize {
    std::env::var("RIODE_BENCH_CARDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(COLUMNS * ROWS)
}

fn card(index: usize) -> ResolvedRect {
    let column = (index % COLUMNS) as f32;
    let row = (index / COLUMNS) as f32;
    ResolvedRect::new(
        24.0 + column * (CARD_W + GAP),
        40.0 + row * (CARD_H + GAP),
        CARD_W,
        CARD_H,
    )
}

/// One glass card: a frosted lens over the backdrop, with its own content inside.
fn glass_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
    let glass = Glass::builder()
        .backend(GlassBackend::Baseline)
        .refraction(60.0)
        .depth(48.0)
        .frost(20.0)
        .build();
    [
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect,
            extent: rect,
            paint: LayerPaint {
                composite: Some(Chain::from_boxes(vec![Box::new(glass)])),
                ..LayerPaint::default()
            },
        },
        solid(
            ResolvedRect::new(rect.x + 12.0, rect.y + 12.0, rect.width - 24.0, 16.0),
            0xF2F4FF,
        ),
        SceneCommand::EndLayer { id: LayerId(id) },
    ]
}

/// One shadow card: paint that reaches outside its box and reads nothing.
fn shadow_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
    [
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect,
            extent: rect,
            paint: LayerPaint {
                underlay: Some(Chain::from_boxes(vec![Box::new(Shadow::elevation(24.0))])),
                ..LayerPaint::default()
            },
        },
        solid(rect, 0x1A1D29),
        SceneCommand::EndLayer { id: LayerId(id) },
    ]
}

fn scene(marker_x: f32, hovered: usize) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0x11131C));
    base.push(solid(
        ResolvedRect::new(marker_x, MARKER_Y, MARKER, MARKER),
        0xFF8C00,
    ));
    scene.push_chunk(base);

    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    let mut next = 1u64;
    for index in 0..cards() {
        let mut rect = card(index);
        // One hovered card changes per frame: the cheapest realistic reason a frame is not idle.
        if index == hovered {
            rect.height += 4.0;
        }
        for command in glass_card(next, rect) {
            chunk.push(command);
        }
        next += 1;
    }
    for index in 0..COLUMNS {
        let column = index as f32;
        let rect = ResolvedRect::new(
            24.0 + column * (CARD_W + GAP),
            40.0 + (ROWS as f32) * (CARD_H + GAP),
            CARD_W,
            56.0,
        );
        for command in shadow_card(next, rect) {
            chunk.push(command);
        }
        next += 1;
    }
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

fn damage_for(marker_x: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(marker_x, MARKER_Y, MARKER + STEP, MARKER));
    damage
}

#[derive(Default)]
struct Totals {
    frames: usize,
    scene_build_ns: u64,
    upload_cpu_ns: u64,
    encode_submit_cpu_ns: u64,
    uploaded_bytes: u64,
    chunk_hits: u64,
    chunk_misses: u64,
    scene_ops: u64,
    rect_vertices: u64,
}

impl Totals {
    fn add(&mut self, counters: &RendererCounters) {
        self.frames += 1;
        self.scene_build_ns += counters.scene_build_ns.unwrap_or(0);
        self.upload_cpu_ns += counters.upload_cpu_ns.unwrap_or(0);
        self.encode_submit_cpu_ns += counters.encode_submit_cpu_ns.unwrap_or(0);
        self.uploaded_bytes += counters.uploaded_bytes.unwrap_or(0);
        self.chunk_hits += counters.chunk_cache_hits.unwrap_or(0);
        self.chunk_misses += counters.chunk_cache_misses.unwrap_or(0);
        self.scene_ops += counters.scene_ops.unwrap_or(0);
        self.rect_vertices += counters.rect_vertices.unwrap_or(0);
    }

    fn mean(&self, total: u64) -> f64 {
        total as f64 / self.frames.max(1) as f64
    }
}

/// Renders the workload and prints the baseline. Not an assertion of a budget: the numbers are the
/// output, and a threshold here would be a guess dressed as a test.
#[test]
fn baseline_workload() {
    riode::runtime::set_renderer_timing_enabled(true);
    let (mut renderer, _readback) = fresh();
    let mut totals = Totals::default();
    let mut coverage_intermediate = 0.0f32;
    let mut coverage_frame = 0.0f32;

    let arm = if std::env::var_os("RIODE_REFERENCE").is_some() {
        "reference (every reuse off)"
    } else {
        "default"
    };

    for frame in 0..WARMUP + FRAMES {
        let marker_x = 24.0 + (frame as f32 * STEP) % (WIDTH as f32 - 80.0);
        let hovered = frame % cards().max(1);
        let scene = scene(marker_x, hovered);
        let damage = damage_for(marker_x);
        let counters = {
            let before = renderer.last_coverage();
            let counters = renderer
                .render_scene_offscreen_counted(&scene, Color::hex(0x11131C), &damage)
                .expect("render");
            let after = renderer.last_coverage();
            if after != before {
                coverage_intermediate += after.intermediate_px;
                coverage_frame += after.frame_px;
            }
            counters
        };
        if frame >= WARMUP {
            totals.add(&counters);
        }
    }

    println!("\n=== renderer workload baseline — arm: {arm} ===");
    println!(
        "scene: {} glass cards + {} shadow cards, {} frames (+{WARMUP} warm-up), {}x{}",
        cards(),
        COLUMNS,
        totals.frames,
        WIDTH,
        HEIGHT
    );
    println!("{:<28} {:>12.1} us", "scene_build (CPU)", totals.mean(totals.scene_build_ns) / 1000.0);
    println!("{:<28} {:>12.1} us", "upload (CPU)", totals.mean(totals.upload_cpu_ns) / 1000.0);
    println!(
        "{:<28} {:>12.1} us",
        "encode+submit (CPU)",
        totals.mean(totals.encode_submit_cpu_ns) / 1000.0
    );
    println!(
        "{:<28} {:>12.1} us",
        "renderer total (CPU)",
        totals.mean(
            totals.scene_build_ns + totals.upload_cpu_ns + totals.encode_submit_cpu_ns
        ) / 1000.0
    );
    println!("{:<28} {:>12}", "ops / frame", totals.mean(totals.scene_ops) as u64);
    println!(
        "{:<28} {:>12}",
        "rect vertices / frame",
        totals.mean(totals.rect_vertices) as u64
    );
    println!(
        "{:<28} {:>12}",
        "uploaded bytes / frame",
        totals.mean(totals.uploaded_bytes) as u64
    );
    println!(
        "{:<28} {:>12.2}",
        "chunk cache hits / frame",
        totals.mean(totals.chunk_hits)
    );
    println!(
        "{:<28} {:>12.2}",
        "chunk cache misses / frame",
        totals.mean(totals.chunk_misses)
    );
    println!("{:<28} {:>12.0} px2", "intermediate uncovered (sum)", coverage_intermediate);
    println!("{:<28} {:>12.0} px2", "frame uncovered (sum)", coverage_frame);
    println!();

    assert!(
        totals.scene_build_ns > 0,
        "renderer timings were not collected, so this run measured nothing"
    );
    assert_eq!(
        coverage_intermediate, 0.0,
        "the workload left an intermediate uncovered, so the numbers describe a wrong frame"
    );
}
