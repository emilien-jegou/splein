use std::sync::Arc;

use riode::foundation::{Point, ResolvedRect, Transform};
use rustc_hash::FxHashMap;

use crate::clip::ClipStack;
use crate::image::ImageGpu;
use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};

use super::{LayerStackEntry, Op};

/// Emission context: batched verts + ordered ops.
pub struct Batch {
    pub clip: ClipStack,
    pub rect_verts: Vec<RectVertex>,
    pub glyph_verts: Vec<GlyphVertex>,
    pub image_verts: Vec<ImageVertex>,
    pub image_binds: Vec<Arc<ImageGpu>>,
    /// Atlas slots referenced by glyphs emitted this frame, per chunk. Replay
    /// touches them so copied text does not age out of the atlas LRU.
    pub atlas_slots: Vec<crate::glyph::atlas::AtlasSlot>,
    pub ops: Vec<Op>,
    pub(super) scale: f32,
    pub(super) barrier: bool,
    pub(super) layer_stack: Vec<LayerStackEntry>,
    pub(super) viewport: ResolvedRect,
    /// Screen-space Y tracking per text run: (last_screen_y, last_frame)
    pub(super) text_motion: FxHashMap<u64, (f32, u64)>,
    pub(super) frame: u64,
}

impl Batch {
    pub fn new() -> Self {
        Self {
            clip: ClipStack::default(),
            rect_verts: Vec::with_capacity(1024),
            glyph_verts: Vec::with_capacity(1024),
            image_verts: Vec::with_capacity(256),
            image_binds: Vec::new(),
            atlas_slots: Vec::new(),
            ops: Vec::new(),
            scale: 1.0,
            barrier: false,
            layer_stack: Vec::new(),
            viewport: ResolvedRect::new(0.0, 0.0, 1.0, 1.0),
            text_motion: FxHashMap::default(),
            frame: 0,
        }
    }

    pub fn set_scale(&mut self, dsf: f32) {
        self.scale = dsf.clamp(0.5, 4.0);
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn set_viewport(&mut self, width: u32, height: u32) {
        self.viewport = ResolvedRect::new(0.0, 0.0, width as f32, height as f32);
    }

    pub fn reset(&mut self) {
        self.frame += 1;
        let current_frame = self.frame;
        // Prune offscreen/dropped text runs older than 2 frames
        self.text_motion
            .retain(|_, (_, f)| current_frame.saturating_sub(*f) <= 2);

        self.clip.reset();
        self.rect_verts.clear();
        self.glyph_verts.clear();
        self.image_verts.clear();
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

    pub fn begin_chunk(&mut self) {
        self.barrier = true;
    }

    pub(super) fn device_tx(&self, t: &Transform) -> Transform {
        Transform::from_scale(self.scale, self.scale).multiply(t)
    }

    pub fn push_clip_device(&mut self, rect: &ResolvedRect) {
        let s = self.scale;
        self.clip.push(&ResolvedRect::new(
            rect.x * s,
            rect.y * s,
            rect.width * s,
            rect.height * s,
        ));
    }

    pub fn push_clip_local(&mut self, rect: &ResolvedRect, t: Transform) {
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
        self.clip
            .push(&riode::scene::integerize_damage(&ResolvedRect::new(
                x0,
                y0,
                x1 - x0,
                y1 - y0,
            )));
    }

    pub(super) fn push_glyph_run(&mut self, count: u32, linear: bool) {
        let sc = self.clip.current();
        let fresh = std::mem::replace(&mut self.barrier, false);
        let extend = match self.ops.last_mut() {
            Some(Op::Glyphs {
                count: c,
                scissor: s,
                linear: l,
                ..
            }) if *s == sc && *l == linear && !fresh => Some(c),
            _ => None,
        };
        match extend {
            Some(c) => *c += count,
            None => self.ops.push(Op::Glyphs {
                start: self.glyph_verts.len() as u32 - count,
                count,
                scissor: sc,
                linear,
            }),
        }
    }
}

impl Default for Batch {
    fn default() -> Self {
        Self::new()
    }
}
