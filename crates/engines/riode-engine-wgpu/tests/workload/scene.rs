// Responsibility: The scene the workload baseline renders, and the counters it accumulates.

use crate::common::{HEIGHT, WIDTH};
use riode::foundation::{Chain, DamageRegion, LayerPaint, Point, ResolvedRect};
use riode::runtime::RendererCounters;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_primitives::primitives::glass::{Glass, GlassBackend};
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::Fill;

/// Frames measured, after a warm-up pass so the first frame's pipeline isolation is not averaged in.
pub(crate) const FRAMES: usize = 40;
pub(crate) const WARMUP: usize = 4;
/// Cards in the glass grid. Overridable with `RIODE_BENCH_CARDS` so the cost can be seen scaling,
/// which is the difference between "glass is expensive" and "glass is expensive per card".
///
/// The grid fits the surface on purpose. An earlier layout used 220x96 cards on this 320x200
/// surface, which put most of the dozen cards off it: their backdrop copies clamped to zero area,
/// their content was clipped away, and the measured frame described a scene no application would
/// draw. What is expensive here is the count -- a capture and a chain per card -- not the card area,
/// which the level timings show is flat from the largest level to the smallest.
pub(crate) const COLUMNS: usize = 4;
pub(crate) const ROWS: usize = 3;
pub(crate) const CARD_W: f32 = 68.0;
pub(crate) const CARD_H: f32 = 52.0;
pub(crate) const GAP: f32 = 8.0;
pub(crate) const MARGIN: f32 = 8.0;
/// The marker that moves, so the frame is partial.
const MARKER: f32 = 20.0;
const MARKER_Y: f32 = 6.0;
pub(crate) const STEP: f32 = 3.0;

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

pub(crate) fn cards() -> usize {
    std::env::var("RIODE_BENCH_CARDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(COLUMNS * ROWS)
}

fn card(index: usize) -> ResolvedRect {
    let column = (index % COLUMNS) as f32;
    let row = (index / COLUMNS) as f32;
    ResolvedRect::new(
        MARGIN + column * (CARD_W + GAP),
        MARGIN + row * (CARD_H + GAP),
        CARD_W,
        CARD_H,
    )
}

/// One glass card: a frosted lens over the backdrop, with its own content inside.
fn glass_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
    let glass = Glass::builder()
        .backend(GlassBackend::Baseline)
        .refraction(40.0)
        .depth(32.0)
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
            ResolvedRect::new(rect.x + 10.0, rect.y + 10.0, rect.width - 20.0, 12.0),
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

pub(crate) fn scene(marker_x: f32, hovered: usize) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let mut base = scene.new_chunk(viewport, Point::ZERO);
    base.push(solid(viewport, 0x11131C));
    base.push(solid(
        ResolvedRect::new(marker_x, MARKER_Y, MARKER, MARKER),
        0xFF8C00,
    ));
    // The shadows sit under the glass rather than on a row of their own: a card casts one, and a
    // row below the grid would fall off the surface the way the old oversized cards did.
    let mut next = 1u64;
    for index in 0..cards() {
        for command in shadow_card(next, card(index)) {
            base.push(command);
        }
        next += 1;
    }
    scene.push_chunk(base);

    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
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
    chunk.fresh = false;
    scene.push_chunk(chunk);
    scene
}

pub(crate) fn damage_for(marker_x: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(marker_x, MARKER_Y, MARKER + STEP, MARKER));
    damage
}

#[derive(Default)]
pub(crate) struct Totals {
    pub(crate) frames: usize,
    pub(crate) scene_build_ns: u64,
    pub(crate) upload_cpu_ns: u64,
    pub(crate) encode_submit_cpu_ns: u64,
    pub(crate) uploaded_bytes: u64,
    pub(crate) chunk_hits: u64,
    pub(crate) chunk_misses: u64,
    pub(crate) scene_ops: u64,
    pub(crate) rect_vertices: u64,
}

impl Totals {
    pub(crate) fn add(&mut self, counters: &RendererCounters) {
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

    pub(crate) fn mean(&self, total: u64) -> f64 {
        total as f64 / self.frames.max(1) as f64
    }
}
