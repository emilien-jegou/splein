// Responsibility: The scene the workload baseline renders, and the counters it accumulates.

use riode::foundation::{Chain, DamageRegion, LayerPaint, Outsets, Point, ResolvedRect};
use riode::runtime::RendererCounters;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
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
const MARKER: f32 = 20.0;
const MARKER_Y: f32 = 4.0;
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

/// One frosted card: a lens over the backdrop, with its own content inside.
///
/// The effect is the engine's own probe rather than a shipped primitive (`common::frost`), so the
/// numbers below describe the engine's capture, chain and composite and not one product's
/// particulars.
fn frost_card(id: u64, rect: ResolvedRect) -> [SceneCommand; 3] {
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
fn card_box(index: usize, hovered: usize) -> ResolvedRect {
    let mut rect = card(index);
    // One hovered card changes per frame: the cheapest realistic reason a frame is not idle.
    if index == hovered {
        rect.height += 4.0;
    }
    rect
}

/// How far a card's shadow paints past its box.
///
/// A chunk's bounds are what damage selects it by, so a chunk bounded by the viewport is selected
/// by *every* damage rect and nothing can be narrowed. This workload bounded every chunk by the
/// viewport until now, which is why its default arm and `RIODE_REFERENCE=1` measured the same 101
/// passes: the frame was repainting everything whatever the damage said.
const SHADOW_REACH: f32 = 48.0;

fn shadow_bounds(index: usize) -> ResolvedRect {
    card(index).outset(Outsets::all(SHADOW_REACH))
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
    scene.push_chunk(base);

    match layout() {
        Layout::Elements => {
            // Shadows stay below every card, so the chunks are pushed in z-order: every shadow
            // chunk first, then every card chunk.
            for index in 0..cards() {
                let mut chunk = scene.new_chunk(shadow_bounds(index), Point::ZERO);
                // Content unchanged since the previous frame, exactly like the card chunk: a fresh
                // chunk is one whose layer targets must be cleared and whose region joins the
                // stale set, and a *root* stale region is erased and repainted whatever the damage
                // says. Marking a stable element fresh repaints the whole grid every frame.
                chunk.fresh = false;
                for command in shadow_card(1 + index as u64, card(index)) {
                    chunk.push(command);
                }
                scene.push_chunk(chunk);
            }
            for index in 0..cards() {
                let rect = card_box(index, hovered);
                let mut chunk = scene.new_chunk(rect, Point::ZERO);
                chunk.fresh = false;
                for command in frost_card(1 + cards() as u64 + index as u64, rect) {
                    chunk.push(command);
                }
                scene.push_chunk(chunk);
            }
        }
        Layout::Panel => {
            // One chunk for the whole panel: its bounds are every card's, so damage to one card
            // selects all of them, and only retention keeps the unchanged ones from rebuilding.
            let mut bounds = shadow_bounds(0);
            for index in 1..cards() {
                bounds = union(bounds, shadow_bounds(index));
            }
            let mut chunk = scene.new_chunk(bounds, Point::ZERO);
            chunk.fresh = false;
            for index in 0..cards() {
                for command in shadow_card(1 + index as u64, card(index)) {
                    chunk.push(command);
                }
            }
            for index in 0..cards() {
                for command in frost_card(1 + cards() as u64 + index as u64, card_box(index, hovered))
                {
                    chunk.push(command);
                }
            }
            scene.push_chunk(chunk);
        }
    }
    scene
}

fn union(a: ResolvedRect, b: ResolvedRect) -> ResolvedRect {
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    ResolvedRect::new(x, y, right - x, bottom - y)
}

/// What a frame must repaint: the marker swept to this position, and the card whose hover changed.
///
/// The raw `Scene` API is told its damage; it does not derive it from dirty nodes the way the
/// widget pipeline does. So a workload that only reported the marker was reporting a frame in
/// which the hovered card's own change was never repainted — masked here only because every chunk
/// was bounded by the viewport and so repainted regardless.
pub(crate) fn damage_for(marker_x: f32, hovered: usize, previous: usize) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(marker_x, MARKER_Y, MARKER + STEP, MARKER));
    for index in [hovered, previous] {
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
