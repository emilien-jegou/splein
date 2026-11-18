// Single responsibility: Scoped builder context for emitting display list commands directly into chunks.

use crate::foundation::{Color, Point, ResolvedRect, Transform};
use crate::scene::chunk::SceneChunk;
use crate::scene::command::{LayerId, SceneCommand};
use crate::scene::glyph::GlyphRun;
use crate::scene::image::ImageSource;
use std::sync::Arc;

/// Context provided to primitives to record display list commands directly into a chunk.
///
/// A custom primitive paints images or glyph runs — anything with its own
/// raster path. Frame inputs (layer identity, resize window, absolute Y
/// origin) come along so a content leaf can paint without the compile pass
/// knowing what the content is.
pub struct PaintContext<'a> {
    chunk: &'a mut SceneChunk,
    layer_id: LayerId,
    resize_window: bool,
    abs_origin_y: f32,
}

impl<'a> PaintContext<'a> {
    /// Constructs a direct-to-chunk paint context (no frame inputs).
    #[inline(always)]
    pub fn new(chunk: &'a mut SceneChunk) -> Self {
        Self {
            chunk,
            layer_id: LayerId::from_packed(0),
            resize_window: false,
            abs_origin_y: 0.0,
        }
    }

    /// Constructs the compile-pass paint context with every frame input a
    /// leaf's paint implementation may need.
    #[inline(always)]
    pub fn for_frame(
        chunk: &'a mut SceneChunk,
        layer_id: LayerId,
        resize_window: bool,
        abs_origin_y: f32,
    ) -> Self {
        Self {
            chunk,
            layer_id,
            resize_window,
            abs_origin_y,
        }
    }

    /// Raw command push, for leaves with command sequences no helper covers.
    #[inline(always)]
    pub fn command(&mut self, command: SceneCommand) {
        self.chunk.push(command);
    }

    /// Marks the chunk as carrying glyph runs (drives settle/idle accounting).
    #[inline(always)]
    pub fn mark_has_glyph_runs(&mut self) {
        self.chunk.has_glyph_runs = true;
    }

    /// Conjunction-writes the chunk's settled flag: content stays unsettled
    /// while any run is still gliding.
    #[inline(always)]
    pub fn and_settled(&mut self, settled: bool) {
        self.chunk.settled = self.chunk.settled && settled;
    }

    /// The display layer identity this node paints into.
    #[inline(always)]
    pub fn layer_id(&self) -> LayerId {
        self.layer_id
    }

    /// Whether the viewport resized within the last few frames: reshapes
    /// during the window may reuse nearby size buckets instead of cold
    /// shaping at every new width.
    #[inline(always)]
    pub fn resize_window(&self) -> bool {
        self.resize_window
    }

    /// Absolute Y of the node's box origin, for baseline settle bookkeeping.
    #[inline(always)]
    pub fn abs_origin_y(&self) -> f32 {
        self.abs_origin_y
    }

    /// Appends a raster image drawing command.
    pub fn draw_image(&mut self, rect: ResolvedRect, image: ImageSource) {
        self.chunk.push(SceneCommand::DrawImage { rect, image });
    }

    /// Appends a shaped glyph-run command.
    pub fn draw_glyphs(&mut self, origin: Point, run: Arc<GlyphRun>, color: Color) {
        self.chunk.push(SceneCommand::DrawGlyphs {
            origin,
            run,
            color,
        });
    }

    /// Scopes commands within a 2D affine transformation matrix.
    pub fn with_transform<F: FnOnce(&mut PaintContext)>(&mut self, t: Transform, f: F) {
        self.chunk.push(SceneCommand::PushTransform(t));
        f(self);
        self.chunk.push(SceneCommand::PopTransform);
    }

    /// Scopes commands within a rectangular clip boundary (square — `radius`
    /// was purged).
    pub fn with_clip<F: FnOnce(&mut PaintContext)>(&mut self, rect: ResolvedRect, f: F) {
        self.chunk.push(SceneCommand::PushClip { rect });
        f(self);
        self.chunk.push(SceneCommand::PopClip);
    }
}
