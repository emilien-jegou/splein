// Responsibility: The workload's geometry, its elements, and what a frame has to repaint.

use riode_core::foundation::{Chain, Geo, LayerPaint, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::runtime::RendererCounters;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::Fill;

/// Frames measured, after a warm-up pass so the first frame's pipeline isolation is not averaged in.
pub(crate) const FRAMES: usize = 40;
pub(crate) const WARMUP: usize = 4;
/// The surface the workload draws on.
///
/// Deliberately not the probes' 320x200. A desktop overlay is a full screen, and on a small surface
/// the elements cannot be far enough apart for a partial frame to be possible: every chunk's bounds
/// overlap its neighbour's, `expand_unclipped_rebuilds` widens a distance reader to its whole chunk,
/// and the widening cascades until the frame is a full repaint. That is what this workload measured
/// until now, whatever damage it was given.
pub(crate) const WIDTH: u32 = 1024;
pub(crate) const HEIGHT: u32 = 600;
/// Cards in the grid. Overridable with `RIODE_BENCH_CARDS` so the cost can be seen scaling,
/// which is the difference between "an effect is expensive" and "an effect is expensive per card".
///
/// What is expensive here is the count -- a capture and a chain per card -- not the card area,
/// which the level timings show is flat from the largest level to the smallest. The gap is wider
/// than a shadow's reach on purpose: two elements that touch are one repaint unit.
pub(crate) const COLUMNS: usize = 4;
pub(crate) const ROWS: usize = 3;
pub(crate) const CARD_W: f32 = 160.0;
pub(crate) const CARD_H: f32 = 100.0;
pub(crate) const GAP: f32 = 76.0;
pub(crate) const MARGIN: f32 = 30.0;
/// The marker that moves, so the frame is partial. It runs in the strip above the grid, so it
/// damages the page and nothing else.
pub(crate) const MARKER: f32 = 20.0;
pub(crate) const MARKER_Y: f32 = 4.0;
pub(crate) const STEP: f32 = 3.0;

pub(crate) fn solid(rect: ResolvedRect, color: u32) -> SceneCommand {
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

pub(crate) fn card(index: usize) -> ResolvedRect {
    let column = (index % COLUMNS) as f32;
    let row = (index / COLUMNS) as f32;
    ResolvedRect::builder()
        .x(MARGIN + column * (CARD_W + GAP))
        .y(MARGIN + row * (CARD_H + GAP))
        .width(CARD_W)
        .height(CARD_H)
        .build()
}

/// One frosted card: a lens over the backdrop, with its own content inside.
///
/// The effect is the engine's own probe rather than a shipped primitive (`common::frost`), so the
/// numbers below describe the engine's capture, chain and composite and not one product's
/// particulars.
pub(crate) fn frost_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
    [
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect,
            extent: rect,
            paint: LayerPaint {
                composite: Some(crate::common::frost()),
                ..LayerPaint::default()
            },
        },
        solid(
            ResolvedRect::builder()
                .x(rect.x + 10.0)
                .y(rect.y + 10.0)
                .width(rect.width - 20.0)
                .height(12.0)
                .build(),
            0xF2F4FF,
        ),
        SceneCommand::EndLayer { id: LayerId(id) },
    ]
}

/// One shadow card: paint that reaches outside its box and reads nothing.
pub(crate) fn shadow_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
    let paint = shadow_paint();
    let extent = shadow_extent(rect, &paint);
    [
        SceneCommand::BeginLayer {
            id: LayerId(id),
            rect,
            extent,
            paint,
        },
        solid(rect, 0x1A1D29),
        SceneCommand::EndLayer { id: LayerId(id) },
    ]
}

/// How the workload packs its chunks, which is the axis retention lives on.
///
/// `elements` is a dock or a desktop of separate windows: each card is its own chunk, so a change
/// to one is the only thing damage can select and the other cards are not even visited.
///
/// `panel` is one surface holding a dozen cards, which is one chunk whatever it draws: a change to
/// any card damages the whole chunk, every card in it is executed, and the only thing that stops
/// the other eleven from being rebuilt is retention — they are keyed on their layer, not on the
/// chunk. The two shapes are not variants of one number: they answer different questions, and the
/// second is the only one where D pays.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    Elements,
    Panel,
}

pub(crate) fn layout() -> Layout {
    match std::env::var("RIODE_BENCH_LAYOUT").ok().as_deref() {
        Some("panel") => Layout::Panel,
        _ => Layout::Elements,
    }
}

pub(crate) fn layout_name() -> &'static str {
    match layout() {
        Layout::Elements => "elements (one chunk per card)",
        Layout::Panel => "panel (one chunk for every card)",
    }
}

/// A card's box, as the hovering frame draws it.
pub(crate) fn card_box(index: usize, hovered: usize) -> ResolvedRect {
    let mut rect = card(index);
    // One hovered card changes per frame: the cheapest realistic reason a frame is not idle.
    if index == hovered {
        rect.height += 4.0;
    }
    rect
}

/// Whether the hover moves from frame to frame.
///
/// `cycle` is a UI under the cursor. `idle` is a UI that changes nothing while something *else*
/// repaints a region overlapping it — a cursor in the page above the grid, which selects the panel
/// chunk without changing a byte of its content. Those two frames are the only shapes that separate
/// damage's work from retention's, and the second had no dial before it.
pub(crate) fn hover_idle() -> bool {
    matches!(
        std::env::var("RIODE_BENCH_HOVER").ok().as_deref(),
        Some("idle")
    )
}

/// The paint applied to each workload shadow.
///
/// Keep the scenario choice here; paint reach is derived from this value through `LayerPaint`.
fn shadow_paint() -> LayerPaint {
    LayerPaint {
        underlay: Some(Chain::from(Shadow::elevation(24.0))),
        ..LayerPaint::default()
    }
}

/// The layer's paint extent, calculated by the primitive's declared reach.
fn shadow_extent(rect: ResolvedRect, paint: &LayerPaint) -> ResolvedRect {
    let geo = Geo::new([rect.width, rect.height], [0.0; 4], 0.0);
    paint.outsets(&geo).grow(&rect)
}

pub(crate) fn shadow_bounds(index: usize) -> ResolvedRect {
    shadow_extent(card(index), &shadow_paint())
}

pub(crate) fn shadow_id(index: usize) -> u64 {
    1 + index as u64
}

pub(crate) fn card_id(index: usize) -> u64 {
    1 + cards() as u64 + index as u64
}

/// What a frame must repaint: the marker swept to this position, and any card whose box changed.
///
/// The raw `Scene` API is told its damage; it does not derive it from dirty nodes the way the
/// widget pipeline does. So a workload that only reported the marker was reporting a frame in
/// which the hovered card's own change was never repainted — masked here only because every chunk
/// was bounded by the viewport and so repainted regardless.
pub(crate) fn damage_for(marker_x: f32, changed: &[usize]) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(marker_x)
            .y(MARKER_Y)
            .width(MARKER + STEP)
            .height(MARKER)
            .build(),
    );
    for &index in changed {
        // The taller box is the one hovering draws, so it covers both states of that card.
        damage.push(card_box(index, index));
    }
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
    /// What chunk replays re-emitted: ops and vertices. Read beside `chunk_hits`, which counts the
    /// frames that paid for a replay; these count the work each one did (R23).
    pub(crate) replay_ops: u64,
    pub(crate) replay_vertices: u64,
    /// GPU time per pass kind, summed over the frames a timestamp read-back described, and how many
    /// frames each kind was actually measured in. The two travel together because a `None` phase
    /// means "no such pass ran", which is not the same as zero.
    pub(crate) gpu: [u64; GPU_PHASES],
    pub(crate) gpu_frames: [usize; GPU_PHASES],
}

/// The pass kinds `GpuPassTimes` reports, in report order.
pub(crate) const GPU_PHASES: usize = 8;

/// Names of `GPU_PHASES`, in the order `Totals::gpu` stores them.
pub(crate) const GPU_PHASE_NAMES: [&str; GPU_PHASES] = [
    "scene",
    "layer",
    "chain",
    "composite",
    "restore",
    "backdrop",
    "overlay",
    "blit",
];

impl Totals {
    pub(crate) fn add(&mut self, counters: &RendererCounters) {
        self.frames += 1;
        if let Some(gpu) = counters.gpu_ns {
            let phases = [
                gpu.scene_ns,
                gpu.layer_ns,
                gpu.chain_ns,
                gpu.composite_ns,
                gpu.restore_ns,
                gpu.backdrop_ns,
                gpu.overlay_ns,
                gpu.blit_ns,
            ];
            for (slot, phase) in phases.into_iter().enumerate() {
                if let Some(ns) = phase {
                    self.gpu[slot] += ns;
                    self.gpu_frames[slot] += 1;
                }
            }
        }
        self.scene_build_ns += counters.scene_build_ns.unwrap_or(0);
        self.upload_cpu_ns += counters.upload_cpu_ns.unwrap_or(0);
        self.encode_submit_cpu_ns += counters.encode_submit_cpu_ns.unwrap_or(0);
        self.uploaded_bytes += counters.uploaded_bytes.unwrap_or(0);
        self.chunk_hits += counters.chunk_cache_hits.unwrap_or(0);
        self.chunk_misses += counters.chunk_cache_misses.unwrap_or(0);
        self.scene_ops += counters.scene_ops.unwrap_or(0);
        self.rect_vertices += counters.rect_vertices.unwrap_or(0);
        self.replay_ops += counters.replayed_ops.unwrap_or(0);
        self.replay_vertices += counters.replayed_vertices.unwrap_or(0);
    }

    pub(crate) fn mean(&self, total: u64) -> f64 {
        total as f64 / self.frames.max(1) as f64
    }

    /// Mean GPU time of the pass kind at `slot`, over the frames it was measured in; `None` when no
    /// frame reported it.
    pub(crate) fn gpu_mean(&self, slot: usize) -> Option<f64> {
        let frames = self.gpu_frames[slot];
        (frames > 0).then(|| self.gpu[slot] as f64 / frames as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_chunk_and_layer_extent_follow_the_primitive_reach() {
        let rect = ResolvedRect::builder()
            .x(100.0)
            .y(80.0)
            .width(160.0)
            .height(100.0)
            .build();
        let paint = shadow_paint();
        let geo = Geo::new([rect.width, rect.height], [0.0; 4], 0.0);
        let expected = paint.outsets(&geo).grow(&rect);

        assert_eq!(shadow_extent(rect, &paint), expected);
        let commands = shadow_card(1, rect);
        let Some(SceneCommand::BeginLayer { extent, .. }) = commands.first() else {
            panic!("a shadow card opens with its layer, got {commands:?}");
        };
        assert_eq!(*extent, expected);
        assert_ne!(expected.x, rect.x);
        assert_ne!(expected.width, rect.width);

        let chunk_rect = card(0);
        let chunk_paint = shadow_paint();
        let chunk_geo = Geo::new([chunk_rect.width, chunk_rect.height], [0.0; 4], 0.0);
        assert_eq!(
            shadow_bounds(0),
            chunk_paint.outsets(&chunk_geo).grow(&chunk_rect)
        );
    }
}
