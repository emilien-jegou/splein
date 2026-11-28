// Responsibility: The chunks the workload re-pushes between frames, and the rule that decides when
// one of them may be reused.

use crate::workload_scene::{
    card, card_box, card_id, cards, frost_card, layout, shadow_bounds, shadow_id, shadow_card, solid,
    Layout, HEIGHT, MARKER, MARKER_Y, WIDTH,
};
use riode::foundation::{Point, ResolvedRect};
use riode::scene::scene::Scene;
use riode::scene::SceneChunk;

/// The workload's chunks, kept from frame to frame.
///
/// A UI does not rebuild its display list every frame. The compile path replays the chunk it
/// compiled last time when the node's content did not change — `scene.push_chunk(replay)` in
/// `pipeline/compile/context.rs`, with the command stream shared by `Arc` so a replay bumps a
/// refcount. That sharing is what keeps the paints *inside* a chunk identical, and a retained
/// layer's key is about identity, so a harness that rebuilt every chunk every frame could not
/// measure retention at all. This one did not, and reusing a chunk here is modelling the product
/// rather than rigging the measurement: the same rule decides it, content unchanged means replay.
pub(crate) struct Bench {
    shadows: Vec<Option<SceneChunk>>,
    cards: Vec<Option<(ResolvedRect, SceneChunk)>>,
    panel: Option<SceneChunk>,
    /// The hover the panel chunk was built for; a different one is a different chunk.
    panel_for: Option<usize>,
}

impl Bench {
    pub(crate) fn new() -> Self {
        Self {
            shadows: (0..cards()).map(|_| None).collect(),
            cards: (0..cards()).map(|_| None).collect(),
            panel: None,
            panel_for: None,
        }
    }

    pub(crate) fn scene(&mut self, marker_x: f32, hovered: usize) -> Scene {
        let viewport = ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        let mut scene = Scene::new();
        let mut base = scene.new_chunk(viewport, Point::ZERO);
        base.push(solid(viewport, 0x11131C));
        base.push(solid(
            ResolvedRect::new(marker_x, MARKER_Y, MARKER, MARKER),
            0xFF8C00,
        ));
        scene.push_chunk(base);
        match layout() {
            Layout::Elements => {
                // Shadows stay below every card, so the chunks are pushed in z-order.
                for index in 0..cards() {
                    let chunk = self.shadow(index);
                    scene.push_chunk(chunk);
                }
                for index in 0..cards() {
                    let chunk = self.card(index, hovered);
                    scene.push_chunk(chunk);
                }
            }
            Layout::Panel => {
                let chunk = self.panel(hovered);
                scene.push_chunk(chunk);
            }
        }
        scene
    }

    fn shadow(&mut self, index: usize) -> SceneChunk {
        if let Some(chunk) = &self.shadows[index] {
            return chunk.clone();
        }
        let mut chunk = SceneChunk::with_commands(shadow_bounds(index), Point::ZERO, Vec::new());
        // Content unchanged since the previous frame: a fresh chunk is one whose layer targets
        // must be cleared and whose region joins the stale set, and a *root* stale region is
        // erased and repainted whatever the damage says.
        chunk.fresh = false;
        for command in shadow_card(shadow_id(index), card(index)) {
            chunk.push(command);
        }
        self.shadows[index] = Some(chunk.clone());
        chunk
    }

    fn card(&mut self, index: usize, hovered: usize) -> SceneChunk {
        let rect = card_box(index, hovered);
        if let Some((box_, chunk)) = &self.cards[index] {
            if *box_ == rect {
                return chunk.clone();
            }
        }
        let mut chunk = SceneChunk::with_commands(rect, Point::ZERO, Vec::new());
        chunk.fresh = false;
        for command in frost_card(card_id(index), rect) {
            chunk.push(command);
        }
        self.cards[index] = Some((rect, chunk.clone()));
        chunk
    }

    fn panel(&mut self, hovered: usize) -> SceneChunk {
        if let (Some(chunk), Some(built_for)) = (&self.panel, self.panel_for) {
            if built_for == hovered {
                return chunk.clone();
            }
        }
        let mut bounds = shadow_bounds(0);
        for index in 1..cards() {
            bounds = union(bounds, shadow_bounds(index));
        }
        let mut chunk = SceneChunk::with_commands(bounds, Point::ZERO, Vec::new());
        chunk.fresh = false;
        for index in 0..cards() {
            for command in shadow_card(shadow_id(index), card(index)) {
                chunk.push(command);
            }
        }
        for index in 0..cards() {
            for command in frost_card(card_id(index), card_box(index, hovered)) {
                chunk.push(command);
            }
        }
        self.panel = Some(chunk.clone());
        self.panel_for = Some(hovered);
        chunk
    }
}

// `union` is the same bounding-box helper the scene uses.
fn union(a: ResolvedRect, b: ResolvedRect) -> ResolvedRect {
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    ResolvedRect::new(x, y, right - x, bottom - y)
}
