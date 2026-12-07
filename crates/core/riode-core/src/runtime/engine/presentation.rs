// Responsibility: What an engine presents — the compiled scene, the window size, the clear colour,
// the device ratio, and the damage that says what of it changed.

use super::imports::*;

use super::Engine;

/// The presentation half of an engine.
///
/// Everything here answers "what is on screen": the scene the last frame compiled, the logical size
/// and device ratio it was laid out at, the background every frame clears to, and the damage ring
/// that tells a backend what it may keep. None of it decides anything about the tree — that is the
/// session (`FrameScheduler`) — and none of it paints; it is the value a backend reads.
pub(super) struct Presentation {
    /// The compiled display list from the most recent frame.
    pub(super) scene: Scene,
    /// Logical (layout) resolution in pixels.
    pub(super) logical_size: (u32, u32),
    /// Clear colour every frame starts from.
    pub(super) background: Color,
    /// Device pixels per logical pixel, as last reported by the platform.
    pub(super) scale_factor: f32,
    /// Damage for the frame being presented.
    pub(super) damage: DamageRegion,
    /// Damage banked by the host between frames, drained into `damage` when the frame starts.
    ///
    /// Separate from `damage` because a resize, a background change or a backend swap can happen
    /// between two frames: the request must survive until a frame can act on it.
    pub(super) pending_damage: DamageRegion,
    /// The reusable overlap of a resize, for the renderer's canvas preservation.
    pub(super) pending_preserved_canvas_rect: Option<ResolvedRect>,
}

impl Presentation {
    /// A presentation for a `width`x`height` window, white, at a device ratio of 1.
    pub(super) fn new(width: u32, height: u32) -> Self {
        Self {
            scene: Scene::new(),
            logical_size: (width.max(1), height.max(1)),
            background: Color::WHITE,
            scale_factor: 1.0,
            damage: DamageRegion::new(),
            pending_damage: DamageRegion::new(),
            pending_preserved_canvas_rect: None,
        }
    }

    /// Marks the whole logical viewport damaged, for the next frame to repaint.
    pub(super) fn mark_full_damage(&mut self) {
        let (w, h) = self.logical_size;
        self.pending_damage
            .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
    }

    /// Moves the damage banked between frames into the frame's own ring.
    pub(super) fn begin_frame_damage(&mut self) {
        self.damage.clear();
        for rect in self.pending_damage.rects() {
            self.damage.push(*rect);
        }
        self.pending_damage.clear();
    }
}

impl Engine {
    /// Configures the base background clear color.
    pub fn set_background(&mut self, color: Color) {
        if self.presentation.background == color {
            return;
        }
        self.presentation.background = color;
        // The persistent canvas keeps undamaged pixels; a new background must repaint every
        // pixel or the change only shows where content happens to change later.
        self.presentation.mark_full_damage();
    }

    /// Current background clear color.
    #[inline(always)]
    pub fn background(&self) -> Color {
        self.presentation.background
    }

    /// Accesses the compiled display list scene from the most recent frame.
    #[inline(always)]
    pub fn scene(&self) -> &Scene {
        &self.presentation.scene
    }

    /// Mutably accesses the scene so extensions can inject overlay chunks.
    #[inline(always)]
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.presentation.scene
    }

    /// Drops overlay chunks injected by extensions in the previous frame.
    ///
    /// Idle frames reuse the compiled scene instead of recompiling it, so
    /// without this an overlay appended every present would accumulate
    /// Drops overlay chunks injected by extensions in the previous frame.
    ///
    /// Idle frames reuse the compiled scene instead of recompiling it, so without this an overlay
    /// appended every present would accumulate duplicate (and possibly stale) copies. The drop is
    /// by tag, not by index, and the bounds it freed are banked as damage: nothing in the tree
    /// under an overlay changed, so the overlay's own disappearance is the only reason to repaint
    /// those pixels.
    pub fn begin_overlay(&mut self) {
        self.presentation.scene.begin_overlays();
    }

    /// Closes the overlay pass: a producer that drew last frame and not this one is erased, so its
    /// box is banked as damage.
    ///
    /// Must run after every extension recorded, before the frame presents.
    pub fn end_overlay(&mut self) {
        self.presentation.scene.end_overlays();
    }

    /// Marks the full viewport damaged on the next frame without resizing.
    ///
    /// For presentation backends with retained canvases (a fresh backend
    /// after an engine/backend swap, a reconfigured surface): their pixels
    /// are undefined, so the next frame must repaint everything rather than
    /// only the incremental damage ring. Idempotent and cheap (one frame).
    pub fn request_full_repaint(&mut self) {
        self.presentation.mark_full_damage();
    }

    /// Current logical resolution dimensions in pixels.
    #[inline(always)]
    pub fn logical_size(&self) -> (u32, u32) {
        self.presentation.logical_size
    }

    /// Accesses the active damaged boundary regions for the current frame.
    #[inline(always)]
    pub fn current_damage(&self) -> &DamageRegion {
        &self.presentation.damage
    }
}
