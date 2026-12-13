use std::sync::Arc;

use rustc_hash::FxHashMap;

use super::imports::*;

use super::{LayerStackEntry, Op, Placement};

#[path = "batch/plan.rs"]
mod plan;

#[path = "batch/motion.rs"]
mod motion;

/// Emission context: batched verts + ordered ops.
pub(crate) struct Batch {
    pub clip: ClipStack,
    pub rect_verts: Vec<RectVertex>,
    pub glyph_verts: Vec<GlyphVertex>,
    pub image_verts: Vec<ImageVertex>,
    /// Tessellated path triangles, `RectVertex`-shaped (pos + fill colour).
    pub path_verts: Vec<RectVertex>,
    pub image_binds: Vec<Arc<ImageGpu>>,
    /// Atlas slots referenced by glyphs emitted this frame, per chunk. Replay
    /// touches them so copied text does not age out of the atlas LRU.
    pub atlas_slots: Vec<crate::glyph::atlas::AtlasSlot>,
    pub ops: Vec<Op>,
    /// The blur stage's per-renderer state (T1.18).
    pub text_shadow: crate::text_shadow::cache::TextShadowStage,
    /// Device-space bounds of each planned op, one-to-one with `ops`.
    ///
    /// The executor needs them to skip a draw the op's own clip already excludes: the clip
    /// narrows the *pixels* to `chunk ∩ damage`, but every op the repainted chunk holds is still
    /// issued and rejected by the rasterizer. One bounds pass in the planner buys that back.
    pub op_bounds: Vec<ResolvedRect>,
    pub(crate) scale: f32,
    pub(super) barrier: bool,
    pub(super) layer_stack: Vec<LayerStackEntry>,
    pub(crate) viewport: ResolvedRect,
    /// Screen-space Y tracking per text run, keyed by run identity.
    pub(super) text_motion: FxHashMap<u64, TextMotion>,
    pub(crate) frame: u64,
    pub(super) current_chunk_fresh: bool,
    /// Content hash of the chunk currently being lowered.
    pub(super) chunk_revision: u64,
    /// Layer id when the chunk is exactly one layer's content.
    pub(super) chunk_layer_id: Option<riode_core::scene::command::LayerId>,
    /// How many layers this chunk has opened so far: the ordinal a nested layer is keyed by.
    pub(super) layer_ordinal: u32,
}

/// One text run's motion state: where it was last drawn, on which frame, and the run itself.
///
/// The run is *held* because its address is the map's key. Without the handle, a run dropped at
/// the end of one frame hands its allocation to the next frame's run at the same address, and the
/// tracker reads that as "the same run moved" — which changes every glyph's Y quantization (4x4
/// phases instead of snapped) for a frame. Same invariant the image cache keeps with `_source`.
pub(super) struct TextMotion {
    /// Held for its address, never read: see the type's own note.
    _run: Arc<riode_core::scene::GlyphRun>,
    pub(crate) last_y: f32,
    pub(crate) frame: u64,
    /// The verdict this entry reached on `frame`, kept so every emission of the run in that
    /// frame reads the same answer.
    ///
    /// A chunk is emitted more than once per frame (a repack mid-stream rolls the batch back and
    /// re-emits it). Re-deriving the verdict from `last_y` on the second emission compares this
    /// frame's position against this frame's position, so the run reads as stationary and its Y
    /// quantization — and with it the atlas slot family — changes between two emissions of the
    /// same text in one frame.
    pub(crate) moving: bool,
}

impl TextMotion {
    /// Tracks `run` at `last_y` on `frame`, holding the run for the entry's lifetime.
    pub(crate) fn tracking(
        run: &Arc<riode_core::scene::GlyphRun>,
        last_y: f32,
        frame: u64,
        moving: bool,
    ) -> Self {
        Self {
            _run: Arc::clone(run),
            last_y,
            frame,
            moving,
        }
    }
}

/// One contiguous same-page stretch of glyph vertices, for the blur stage to
/// replay and the executor to cull by.
#[derive(Copy, Clone, Debug)]
pub(crate) struct RunSegment {
    pub(crate) vert_start: u32,
    pub(crate) vert_count: u32,
    pub(crate) page: u16,
}

/// Append cursors captured by [`Batch::checkpoint`].
#[derive(Copy, Clone, Debug)]
pub(crate) struct BatchCheckpoint {
    rect: usize,
    glyph: usize,
    path: usize,
    image: usize,
    image_bind: usize,
    ops: usize,
    atlas: usize,
}

impl Batch {
    pub(crate) fn new() -> Self {
        Self {
            clip: ClipStack::default(),
            rect_verts: Vec::with_capacity(1024),
            glyph_verts: Vec::with_capacity(1024),
            image_verts: Vec::with_capacity(256),
            path_verts: Vec::with_capacity(256),
            image_binds: Vec::new(),
            atlas_slots: Vec::new(),
            ops: Vec::new(),
            text_shadow: crate::text_shadow::cache::TextShadowStage::new(),
            op_bounds: Vec::new(),
            scale: 1.0,
            barrier: false,
            layer_stack: Vec::new(),
            viewport: ResolvedRect::new(0.0, 0.0, 1.0, 1.0),
            text_motion: FxHashMap::default(),
            frame: 0,
            current_chunk_fresh: false,
            chunk_revision: 0,
            chunk_layer_id: None,
            layer_ordinal: 0,
        }
    }

    /// Books this batch's GPU allocations into `meter` — the renderer's ledger.
    ///
    /// Called once by the renderer at construction. A `Batch` built on its own keeps a private
    /// ledger, so a unit test's textures never land in a renderer's total.
    pub(crate) fn with_meter(mut self, meter: Arc<crate::report::GpuMeter>) -> Self {
        self.text_shadow.set_meter(meter);
        self
    }

    pub(crate) fn set_scale(&mut self, dsf: f32) {
        self.scale = dsf.clamp(0.5, 4.0);
    }

    /// The factor every device-space conversion in this frame uses.
    ///
    /// The one authority on the number: it is clamped here, and a caller that converts logical px
    /// itself has to read it back rather than keep the unclamped value it passed to
    /// [`Self::set_scale`]. The base fill did the second thing, and a `density 4 × render_scale 2`
    /// frame therefore erased twice the rect it repainted.
    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn set_viewport(&mut self, width: u32, height: u32) {
        self.viewport = ResolvedRect::new(0.0, 0.0, width as f32, height as f32);
    }

    pub(crate) fn reset(&mut self) {
        self.frame += 1;
        let current_frame = self.frame;
        // Prune offscreen/dropped text runs older than 2 frames
        self.text_motion
            .retain(|_, motion| current_frame.saturating_sub(motion.frame) <= 2);
        // Prune stale blurred silhouettes past their retention window.
        self.text_shadow.begin_frame(current_frame);

        self.clip.reset();
        self.rect_verts.clear();
        self.glyph_verts.clear();
        self.image_verts.clear();
        self.path_verts.clear();
        self.image_binds.clear();
        self.atlas_slots.clear();
        self.ops.clear();
        self.barrier = false;
        if !self.layer_stack.is_empty() {
            tracing::warn!(
                "riode-wgpu: {} unclosed filter layer(s) at frame end (unbalanced BeginLayer/EndLayer)",
                self.layer_stack.len()
            );
            self.layer_stack.clear();
        }
    }

    /// Snapshot of every append cursor, so a speculative chunk emission can be
    /// rolled back before replaying the cached stream for each damage clip.
    pub(crate) fn checkpoint(&self) -> BatchCheckpoint {
        BatchCheckpoint {
            rect: self.rect_verts.len(),
            glyph: self.glyph_verts.len(),
            path: self.path_verts.len(),
            image: self.image_verts.len(),
            image_bind: self.image_binds.len(),
            ops: self.ops.len(),
            atlas: self.atlas_slots.len(),
        }
    }

    pub(crate) fn truncate(&mut self, checkpoint: BatchCheckpoint) {
        self.rect_verts.truncate(checkpoint.rect);
        self.glyph_verts.truncate(checkpoint.glyph);
        self.path_verts.truncate(checkpoint.path);
        self.image_verts.truncate(checkpoint.image);
        self.image_binds.truncate(checkpoint.image_bind);
        self.ops.truncate(checkpoint.ops);
        self.atlas_slots.truncate(checkpoint.atlas);
    }

    pub(crate) fn begin_chunk(&mut self, fresh: bool) {
        self.barrier = true;
        self.current_chunk_fresh = fresh;
    }

    pub(super) fn device_tx(&self, t: &Transform) -> Transform {
        Transform::from_scale(self.scale, self.scale).multiply(t)
    }

    pub(crate) fn push_clip_device(&mut self, rect: &ResolvedRect) {
        let s = self.scale;
        self.clip.push(
            &ResolvedRect::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s),
            riode_core::foundation::ClipAxes::BOTH,
        );
    }

    pub(crate) fn push_clip_local(
        &mut self,
        rect: &ResolvedRect,
        t: Transform,
        axes: riode_core::foundation::ClipAxes,
    ) {
        let mut x0 = f32::INFINITY;
        let mut y0 = f32::INFINITY;
        let mut x1 = f32::NEG_INFINITY;
        let mut y1 = f32::NEG_INFINITY;
        for (x, y) in [
            (rect.x, rect.y),
            (rect.x + rect.width, rect.y),
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y + rect.height),
        ] {
            let p = t.transform_point(Point::new(x, y));
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        self.clip.push(
            &riode_core::scene::integerize_damage(&ResolvedRect::new(x0, y0, x1 - x0, y1 - y0)),
            axes,
        );
    }

    /// Appends one tessellated path's triangles and its draw op.
    ///
    /// Vertices are already device-px; the scissor is the clip's current box.
    /// Two adjacent path draws under the same clip extend one op, like glyph
    /// runs — a card's icon and its badge are one draw.
    pub(crate) fn push_path(&mut self, tris: &[RectVertex]) {
        if tris.is_empty() {
            return;
        }
        let count = counts::fitted(tris.len());
        let start = counts::fitted(self.path_verts.len());
        self.path_verts.extend_from_slice(tris);
        let scissor = self.clip.current();
        let extend = match self.ops.last_mut() {
            Some(Op::Path { count: c, scissor: s, .. }) if *s == scissor => Some(c),
            _ => None,
        };
        match extend {
            Some(c) => *c += count,
            None => self.ops.push(Op::Path {
                start,
                count,
                scissor,
            }),
        }
    }

    pub(super) fn push_glyph_run(&mut self, count: u32, linear: bool, page: u16) {
        let sc = self.clip.current();
        let fresh = std::mem::replace(&mut self.barrier, false);
        let extend = match self.ops.last_mut() {
            Some(Op::Glyphs {
                count: c,
                scissor: s,
                linear: l,
                page: p,
                ..
            }) if *s == sc && *l == linear && *p == page && !fresh => Some(c),
            _ => None,
        };
        match extend {
            Some(c) => *c += count,
            None => self.ops.push(Op::Glyphs {
                start: counts::fitted(self.glyph_verts.len()) - count,
                count,
                scissor: sc,
                linear,
                page,
            }),
        }
    }
}

impl Default for Batch {
    fn default() -> Self {
        Self::new()
    }
}
