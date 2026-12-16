// Single responsibility: Engine-facing primitive traits — placed drawing
// items plus the sink core lowers chunks into.
//
// This is the backend boundary: core owns the stack walk, clip accumulation,
// and placement policy; engines implement pixel methods and never match on
// `SceneCommand`, never walk framing state, never decide placement. A backend
// that cannot rasterize a primitive simply doesn't override its method: the
// default is a no-op that logs once, so new core primitives can never break
// or crash an engine.
//
// Items are chunk-local: the consumer applies the chunk base
// (`translate(abs_origin) * placement`, see [`chunk_base`]) plus its own
// root device transform (tile offset, device scale) as one matrix around
// them. Transform-only motion keeps reusing lowered content because the base
// stays out of the items.
//
// `DrawRect`/`DrawShadow` and the folded opacity are gone: a node's paint is
// its material layer, so the sink's primitives are glyph runs, images and the
// layer open/close pair.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::foundation::{ClipAxes, Color, ImageCut, LayerPaint, Point, ResolvedRect, Transform};
use crate::scene::chunk::SceneChunk;
use crate::scene::command::SceneCommand;
use crate::scene::glyph::GlyphRun;
use crate::scene::image::ImageSource;
use crate::scene::stack::SceneStack;
use std::sync::Arc;

/// Which raster path a glyph run takes. Decided by core from the absolute
/// transform — engines just branch to their existing implementations.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GlyphRaster {
    /// Translation-only: integer-anchored analytic blits.
    Aligned,
    /// Scale/skew/rotation present: exact fractional placement.
    Transformed,
}

/// A clip in chunk-local space with the absolute transform active when it
/// was pushed. The engine builds its native mask from both. Clips are
/// square — `radius` was purged.
#[derive(Clone, Debug)]
pub struct PlacedClip {
    pub rect: ResolvedRect,
    pub transform: Transform,
    /// Which axes this clip cuts. Both, unless a view asked for one.
    pub axes: ClipAxes,
}

/// A shaped glyph run, fully placed. `origin` is absolute in chunk-local
/// space with the settle adjustment already baked in — the engine adds its
/// root device transform and rasterizes.
#[derive(Clone, Debug)]
pub struct PlacedGlyphs<'a> {
    pub origin: Point,
    pub run: &'a Arc<GlyphRun>,
    pub color: Color,
    pub transform: Transform,
    pub raster: GlyphRaster,
    /// The run's shadow, or `None`. Shared with the command by `Arc`.
    pub shadow: Option<&'a crate::scene::glyph_shadow::SharedGlyphShadow>,
}

/// A raster image quad, fully placed.
#[derive(Clone, Debug)]
pub struct PlacedImage<'a> {
    pub rect: ResolvedRect,
    pub image: &'a ImageSource,
    pub transform: Transform,
    /// The colour the image is modulated by; white paints it as it is.
    pub tint: Color,
    /// The shape the image's own pixels are cut to, when its paint states one.
    pub cut: Option<ImageCut>,
}

/// A raster whose pixels are replaced in place, fully placed.
///
/// The handle rides whole rather than as a borrowed source: its pixels are read by the backend at draw
/// time, and the generation in it is what says "this is a newer frame than the texture I hold".
#[derive(Clone, Debug)]
pub struct PlacedSceneImage<'a> {
    pub rect: ResolvedRect,
    pub image: &'a crate::scene::scene_image::SceneImage,
    pub transform: Transform,
    /// The colour the frame is modulated by; white paints it as it is.
    pub tint: Color,
    /// The shape the frame's own pixels are cut to, when its paint states one.
    pub cut: Option<ImageCut>,
}

/// A placed [`SceneImage`](crate::scene::scene_image::SceneImage) command's payload.
///
/// `(tint, cut)` travels as a pair because they are always read together and both are copies: a
/// position-only signature would be four arguments long for no gain in clarity.
fn placed_scene_image<'a>(
    rect: ResolvedRect,
    image: &'a crate::scene::scene_image::SceneImage,
    transform: Transform,
    paint: (Color, Option<ImageCut>),
) -> PlacedSceneImage<'a> {
    PlacedSceneImage {
        rect,
        image,
        transform,
        tint: paint.0,
        cut: paint.1,
    }
}

/// A vector path, fully placed: local segments, the node's box, fill and
/// optional stroke, under the chunk's transform.
#[derive(Clone, Debug)]
pub struct PlacedPath<'a> {
    pub rect: ResolvedRect,
    pub path: &'a Arc<crate::foundation::path::PathData>,
    /// The fill, or `None` when the shape is drawn as an outline only.
    pub fill: Option<Color>,
    pub stroke: Option<&'a crate::foundation::path::PathStroke>,
    pub transform: Transform,
}


/// A material chain stamped as one direct draw, fully placed.
///
/// Emitted when the chain needs no isolation (`LayerPaint::requires_isolation`
/// false): the engine composites the composed program straight into its
/// current destination. The paint rides along so the engine can reuse its
/// composed-shader path unchanged — the same bundle an isolated layer's
/// `begin_layer` would carry.
#[derive(Clone, Debug)]
pub struct PlacedMaterial<'a> {
    /// The node's own box: shape geometry is resolved against it.
    pub rect: ResolvedRect,
    /// The box the paint must cover (the paint outsets); the stamp quad and
    /// its scissor read this, geometry reads `rect`.
    pub extent: ResolvedRect,
    pub transform: Transform,
    pub paint: &'a LayerPaint,
}

/// An isolated layer carrying its paint bundle, fully placed.
///
/// The paint rides along as the contract for the shader rewrite: the
/// current wgpu sink reads `None`/`Some` only to decide "isolation
/// blit", and composites the layer's content unchanged — no material
/// pass runs yet. `None` and `Some` therefore render identically today.
#[derive(Clone, Debug)]
pub struct PlacedLayer<'a> {
    pub id: crate::scene::command::LayerId,
    /// The node's own box: shape geometry is resolved against it.
    pub rect: ResolvedRect,
    /// The box the layer must cover (the paint outsets): it sizes the layer
    /// target and bounds the composite.
    pub extent: ResolvedRect,
    pub paint: &'a LayerPaint,
    pub transform: Transform,
    /// What the layer's mask is cut against, when it has one. The tree decided it: a node with
    /// children produced the layer, so its mask cuts the whole content rather than its own surface.
    pub mask_cut: crate::scene::command::MaskCut,
}

fn warn_ignored(what: &'static str, flag: &AtomicBool, counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
    if !flag.swap(true, Ordering::Relaxed) {
        tracing::warn!("backend ignores primitive `{what}` (further occurrences silent)");
    }
}

/// Per-primitive drop counters: how many placed items the active sink
/// declined to rasterize. Non-zero means the backend doesn't implement that
/// primitive — visible degradation, not a crash.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SinkDiagnostics {
    pub ignored_glyph_runs: u64,
    pub ignored_image: u64,
    pub ignored_material: u64,
}

static IGNORED_GLYPH_RUNS: AtomicU64 = AtomicU64::new(0);
static IGNORED_IMAGE: AtomicU64 = AtomicU64::new(0);
static IGNORED_MATERIAL: AtomicU64 = AtomicU64::new(0);
static IGNORED_PATHS: AtomicU64 = AtomicU64::new(0);

/// Snapshot of the cumulative ignored-primitive counters.
pub fn sink_ignored_counts() -> SinkDiagnostics {
    SinkDiagnostics {
        ignored_glyph_runs: IGNORED_GLYPH_RUNS.load(Ordering::Relaxed),
        ignored_image: IGNORED_IMAGE.load(Ordering::Relaxed),
        ignored_material: IGNORED_MATERIAL.load(Ordering::Relaxed),
    }
}

/// Engine-facing raster contract: one method per primitive, all defaulting
/// to a log-once no-op so backends implement only what they can paint.
pub trait SceneSink {
    /// Pushes a clip mask built from the absolute rect and transform.
    /// Mask construction is rendering, so this (and pop) is the one
    /// framing concept engines keep.
    fn push_clip(&mut self, _clip: &PlacedClip) {}
    /// Pops the most recent clip mask.
    fn pop_clip(&mut self) {}
    /// Paints a placed glyph run.
    fn glyphs(&mut self, _g: &PlacedGlyphs) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        warn_ignored("glyphs", &WARNED, &IGNORED_GLYPH_RUNS);
    }
    /// Paints a placed image.
    fn image(&mut self, _i: &PlacedImage) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        warn_ignored("image", &WARNED, &IGNORED_IMAGE);
    }
    /// Paints a raster whose pixels are replaced in place.
    ///
    /// The default hands the *current frame* to [`Self::image`], which is what an engine did before
    /// this command existed: correct, and it re-uploads every frame because the frame's identity is
    /// its bytes. An engine that keeps a texture per handle overrides this and writes in place.
    fn scene_image(&mut self, s: &PlacedSceneImage) {
        let frame = s.image.frame();
        self.image(&PlacedImage {
            rect: s.rect,
            image: &frame,
            transform: s.transform,
            tint: s.tint,
            cut: s.cut,
        });
    }
    /// Paints a placed vector path. The default warns once and skips, like
    /// glyphs: an engine without a path stage degrades visibly rather than
    /// painting a box in its place.
    fn path(&mut self, _p: &PlacedPath) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        warn_ignored("path", &WARNED, &IGNORED_PATHS);
    }
    /// Stamps a placed material chain as one direct draw.
    fn material(&mut self, _m: &PlacedMaterial) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        warn_ignored("material", &WARNED, &IGNORED_MATERIAL);
    }
    /// Stamps an `after_children` overlay after the node's children.
    fn after_children(&mut self, m: &PlacedMaterial) {
        self.material(m);
    }
    /// Opens an isolated layer. The default treats it as a plain clip, so
    /// engines that don't implement layers degrade to clip semantics
    /// instead of dropping content.
    fn begin_layer(&mut self, layer: &PlacedLayer) {
        self.push_clip(&PlacedClip {
            rect: layer.extent,
            transform: layer.transform,
            axes: ClipAxes::BOTH,
        });
    }
    /// Closes the most recent layer (matching pop for the default clip).
    fn end_layer(&mut self) {
        self.pop_clip();
    }
}

/// Chunk base as a single transform: `translate(abs_origin) * placement`.
/// The consumer composes this with its root device transform once per chunk
/// instead of re-deriving placement per command.
pub fn chunk_base(chunk: &SceneChunk) -> Transform {
    Transform::from_translation(chunk.abs_origin.x, chunk.abs_origin.y).multiply(&chunk.placement)
}

/// Lowers one chunk's command stream into sink calls — the single stack walk
/// in the codebase. `base` is the chunk base (`translate(abs_origin) *
/// placement`, see [`chunk_base`]); it is the walk's root frame, so absolute
/// transforms — including the glyph raster verdict — account for placement
/// scale. Transforms are absolute in chunk-local space, glyph runs carry
/// their settle rounding and raster path.
pub fn lower_chunk(commands: &[SceneCommand], base: &Transform, sink: &mut impl SceneSink) {
    let mut stack = SceneStack::new(Transform::IDENTITY);
    stack.push_transform(base);
    let checkpoint = stack.checkpoint();
    for cmd in commands {
        match cmd {
            SceneCommand::PushTransform(t) => stack.push_transform(t),
            SceneCommand::PopTransform => stack.pop_transform(),
            SceneCommand::PushOffset(p) => stack.push_offset(*p),
            SceneCommand::PopOffset => stack.pop_transform(),
            SceneCommand::PushClip { rect, axes } => sink.push_clip(&PlacedClip {
                rect: *rect,
                transform: stack.transform(),
                axes: *axes,
            }),
            SceneCommand::PopClip => sink.pop_clip(),
            SceneCommand::BeginLayer {
                id,
                rect,
                extent,
                paint,
                mask_cut,
            } => sink.begin_layer(&PlacedLayer {
                id: *id,
                rect: *rect,
                extent: *extent,
                paint,
                transform: stack.transform(),
                mask_cut: *mask_cut,
            }),
            SceneCommand::EndLayer { .. } => sink.end_layer(),
            SceneCommand::DrawGlyphs { origin, run, color, shadow } => {
                let t = stack.transform();
                sink.glyphs(&PlacedGlyphs {
                    origin: *origin,
                    run,
                    color: *color,
                    transform: t,
                    raster: if crate::scene::has_scale_or_skew(&t) {
                        GlyphRaster::Transformed
                    } else {
                        GlyphRaster::Aligned
                    },
                    shadow: shadow.as_ref(),
                })
            }
            SceneCommand::DrawPath {
                rect,
                path,
                fill,
                stroke,
            } => {
                sink.path(&PlacedPath {
                    rect: *rect,
                    path,
                    fill: *fill,
                    stroke: stroke.as_ref(),
                    transform: stack.transform(),
                });
            }
            SceneCommand::DrawImage {
                rect,
                image,
                tint,
                cut,
            } => sink.image(&PlacedImage {
                rect: *rect,
                image,
                transform: stack.transform(),
                tint: *tint,
                cut: *cut,
            }),
            SceneCommand::DrawSceneImage {
                rect,
                image,
                tint,
                cut,
            } => sink.scene_image(&placed_scene_image(*rect, image, stack.transform(), (*tint, *cut))),
            SceneCommand::DrawSurface { rect, extent, paint } => {
                sink.material(&PlacedMaterial {
                    rect: *rect,
                    extent: *extent,
                    paint,
                    transform: stack.transform(),
                });
            }
            SceneCommand::DrawAfterChildren {
                rect,
                extent,
                paint,
            } => {
                sink.after_children(&PlacedMaterial {
                    rect: *rect,
                    extent: *extent,
                    paint,
                    transform: stack.transform(),
                });
            }
        }
    }
    stack.restore(checkpoint);
}
