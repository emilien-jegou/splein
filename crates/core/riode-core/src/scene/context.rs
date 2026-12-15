// Single responsibility: Scoped builder context for emitting display list commands directly into chunks.

use crate::foundation::{ClipAxes, Color, ImageCut, Point, ResolvedRect, Transform};
use crate::scene::chunk::SceneChunk;
use crate::scene::command::SceneCommand;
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
    resize_window: bool,
    abs_origin_y: f32,
}

#[bon::bon]
impl<'a> PaintContext<'a> {
    /// Constructs a direct-to-chunk paint context (no frame inputs).
    #[inline(always)]
    pub fn new(chunk: &'a mut SceneChunk) -> Self {
        Self {
            chunk,
            resize_window: false,
            abs_origin_y: 0.0,
        }
    }

    /// Constructs the compile-pass paint context with every frame input a
    /// leaf's paint implementation may need.
    #[inline(always)]
    pub fn for_frame(chunk: &'a mut SceneChunk, resize_window: bool, abs_origin_y: f32) -> Self {
        Self {
            chunk,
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

    /// Appends a raster image drawing command, modulated by `tint` and cut to `cut`.
    ///
    /// `Color::WHITE` paints the image's own pixels; anything else modulates them, which is what
    /// makes one monochrome icon serve every state a control has. `cut` is the node's shape,
    /// resolved against its box: replaced content has no paint to shape, so the quad is cut.
    #[builder]
    pub fn draw_image(
        &mut self,
        rect: ResolvedRect,
        image: ImageSource,
        tint: Color,
        cut: Option<ImageCut>,
    ) {
        self.chunk.push(SceneCommand::DrawImage {
            rect,
            image,
            tint,
            cut,
        });
    }

    /// Appends a raster whose pixels are replaced in place.
    ///
    /// The twin of [`Self::draw_image`] with one difference that is the whole feature: the identity is
    /// the handle, so a renderer keeps one texture for the life of the handle and writes each frame
    /// into it. `cut` is the node's shape, resolved against its box, exactly as it is for a still.
    #[builder]
    pub fn draw_scene_image(
        &mut self,
        rect: ResolvedRect,
        image: crate::scene::scene_image::SceneImage,
        tint: Color,
        cut: Option<ImageCut>,
    ) {
        self.chunk.push(SceneCommand::DrawSceneImage {
            rect,
            image,
            tint,
            cut,
        });
    }

    /// Appends a shaped glyph-run command. `shadow` is the run's resolved
    /// shadow (T1.18) or `None`; a shadow paints under the run.
    #[builder]
    pub fn draw_glyphs(
        &mut self,
        origin: Point,
        run: Arc<GlyphRun>,
        color: Color,
        shadow: Option<Arc<crate::scene::glyph_shadow::GlyphShadow>>,
    ) {
        self.chunk.push(SceneCommand::DrawGlyphs {
            origin,
            run,
            color,
            shadow,
        });
    }

    /// Scopes commands within a 2D affine transformation matrix.
    pub fn with_transform<F: FnOnce(&mut PaintContext)>(&mut self, t: Transform, f: F) {
        self.chunk.push(SceneCommand::PushTransform(t));
        f(self);
        self.chunk.push(SceneCommand::PopTransform);
    }

    /// Scopes commands within a rectangular clip boundary (square — `radius`
    /// was purged), on both axes.
    pub fn with_clip<F: FnOnce(&mut PaintContext)>(&mut self, rect: ResolvedRect, f: F) {
        self.with_clip_axes(rect, ClipAxes::BOTH, f);
    }

    /// Scopes commands within a clip that cuts only the axes named.
    ///
    /// `clip-y=false` is what lets a horizontally scrolling strip keep the shadow its children
    /// cast above the box: the scissor is narrowed on x and left alone on y.
    pub fn with_clip_axes<F: FnOnce(&mut PaintContext)>(
        &mut self,
        rect: ResolvedRect,
        axes: ClipAxes,
        f: F,
    ) {
        self.chunk.push(SceneCommand::PushClip { rect, axes });
        f(self);
        self.chunk.push(SceneCommand::PopClip);
    }
}
