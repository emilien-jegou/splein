// Single responsibility: Backend-agnostic display list drawing commands.

mod hash;

use self::hash::{
    color_bits, cut_bits, hash_paint, image_bits, point_bits, rect_bits,
};
pub use self::hash::transform_bits;

use crate::foundation::{
    ClipAxes, Color, ImageCut, LayerPaint, Pass, Point, ResolvedRect, Transform, hash_descriptor,
};
use crate::scene::glyph::GlyphRun;
use crate::scene::image::ImageSource;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Stable identifier for cached layer-backed display list subtrees.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(pub u64);

impl LayerId {
    /// Wraps a packed generational node identity as a layer cache key.
    #[inline(always)]
    pub const fn from_packed(packed: u64) -> Self {
        Self(packed)
    }
}

/// Where a layer's mask applies.
///
/// A mask is coverage that multiplies what it is attached to, so a layer has to say what it is cut
/// against: the node's own surface, or everything the layer produced. Only the tree can answer — a
/// node with children produced the layer, so its mask has to cut the whole content or the children
/// paint uncut — and the answer travels with the command rather than being inferred from the paint's
/// composite chain, which a mask-opened layer does not have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaskCut {
    /// The node's own surface, and nothing its children painted.
    #[default]
    Surface,
    /// Everything the layer produced, children included.
    Content,
}

/// Abstract display list drawing and state transformation commands.
///
/// A node's phase-ordered paint travels with layer commands; direct surface
/// draws use [`SceneCommand::DrawSurface`]. Glyph runs and images remain
/// separate content commands. Clips are square.
#[derive(Clone, Debug)]
pub enum SceneCommand {
    PushTransform(Transform),
    PopTransform,
    PushOffset(Point),
    PopOffset,
    PushClip {
        rect: ResolvedRect,
        /// Which axes this clip cuts: `clip` states both, `clip_x`/`clip_y` one.
        axes: ClipAxes,
    },
    PopClip,
    /// Opens an isolated layer. `rect` is the node's own box (shape
    /// geometry), `extent` the box its paint must cover (the paint outsets);
    /// the engine sizes the target from `extent` and resolves geometry from
    /// `rect`.
    BeginLayer {
        id: LayerId,
        rect: ResolvedRect,
        extent: ResolvedRect,
        paint: LayerPaint,
        /// What this layer's mask is cut against. The tree decides it, because
        /// only the tree knows whether the layer has children.
        mask_cut: MaskCut,
    },
    EndLayer {
        id: LayerId,
    },
    /// A raster image, tinted by `tint` on its way to the target.
    ///
    /// The tint is one colour for the whole quad, and white is the identity: an image that names
    /// none paints its own pixels. It rides on the command rather than on the paint because an
    /// image leaf has no layer — the vertex colour slot the pipeline already carries is the whole
    /// of what a tint costs.
    DrawImage {
        rect: ResolvedRect,
        image: ImageSource,
        tint: Color,
        /// The shape the image's own pixels are cut to, when its paint states one. An image is
        /// replaced content, so it cannot be painted round: the quad is cut instead.
        cut: Option<ImageCut>,
    },
    /// A raster whose pixels are replaced in place, named by a handle rather than by its bytes.
    ///
    /// The command list does not change when a frame arrives: the handle is the identity, and a
    /// backend that keeps a texture per handle writes the new pixels into the one it already has. A
    /// backend with no scene-image path draws [`SceneImage::frame`] and re-uploads per frame — the
    /// behaviour every engine had before this existed.
    DrawSceneImage {
        rect: ResolvedRect,
        image: crate::scene::scene_image::SceneImage,
        tint: Color,
        /// The shape the frame's own pixels are cut to, exactly as [`Self::DrawImage`]'s `cut`.
        cut: Option<ImageCut>,
    },
    /// A surface chain stamped as one direct draw (no isolation needed —
    /// see [`LayerPaint::requires_isolation`]). Isolation chains keep
    /// `BeginLayer`/`EndLayer`.
    DrawSurface {
        rect: ResolvedRect,
        extent: ResolvedRect,
        paint: LayerPaint,
    },
    /// A vector path, in the node's local coordinates, painted as a fill
    /// and an optional stroke — either of which may be absent. The path rides behind an `Arc` like a
    /// glyph run: immutable, shared by identity. The engines rasterize it; one
    /// that has no path stage yet falls back to the sink's
    /// ignore-with-warning default, like glyphs.
    DrawPath {
        rect: ResolvedRect,
        path: Arc<crate::foundation::path::PathData>,
        /// The fill, or `None` for a shape the document leaves unfilled.
        ///
        /// `fill="none"` is an *absence*, not a transparent paint: a transparent fill still
        /// tessellates and still costs a draw for a surface nothing can see, and an icon set is
        /// mostly strokes. The same rule holds for the stroke on the line below.
        fill: Option<Color>,
        stroke: Option<crate::foundation::path::PathStroke>,
    },
    /// `after_children` overlay stamped directly after inline children.
    DrawAfterChildren {
        /// The node's own box: what the overlay's geometry resolves against.
        rect: ResolvedRect,
        /// That box grown by the paint's outsets: the quad the draw has to cover.
        extent: ResolvedRect,
        paint: LayerPaint,
    },
    DrawGlyphs {
        origin: Point,
        run: Arc<GlyphRun>,
        color: Color,
        /// The run's shadow, resolved by the text leaf from the shared
        /// `shadow` grammar. `None` paints no shadow stage.
        shadow: Option<Arc<crate::scene::glyph_shadow::GlyphShadow>>,
    },
}

impl SceneCommand {
    /// Whether this command paints pixels, as opposed to chunk framing.
    ///
    /// Push/Pop state commands are per-chunk overhead, not work: a culled
    /// subtree must move this count by zero, so "commands emitted" counts
    /// only drawing commands.
    pub fn is_drawing(&self) -> bool {
        matches!(
            self,
            SceneCommand::DrawImage { .. }
                | SceneCommand::DrawSurface { .. }
                | SceneCommand::DrawAfterChildren { .. }
                | SceneCommand::DrawGlyphs { .. }
        )
    }
}

/// Content hash of a chunk-local command stream, for cross-frame encode reuse.
///
/// Placement-independent by construction: the root offset is rebased to
/// `(0,0)` and the root transform hoisted into `SceneChunk::placement`, so
/// equal hashes mean equal paint content wherever the chunk sits. Shared
/// payloads (`GlyphRun`, image bytes, paint chains) hash by allocation
/// identity — they are immutable behind `Arc`, so a changed payload is always
/// a new allocation, and re-deriving their content would cost more than the
/// reuse is worth.
///
/// That makes the hash **address-valued, not content-valued**, which puts a
/// duty on whoever retains it: the holder must keep the named allocations alive
/// for as long as it keeps the hash. A freed payload's address can be recycled
/// by an unrelated one, so a key that outlived its allocation can match a chunk
/// it never described. The chunk cache discharges that by holding the stream it
/// keyed on.
///
/// A paint bundle is hashed whole ([`hash_paint`]) rather than by its chains
/// alone: `resolution`, `boundary` and `mask` are how the bundle *lands*, so a
/// key that stopped at the chains would replay an encode built for a different
/// target size, a different out-of-capture read, or no coverage.
/// [`SceneCommand::DrawSceneImage`]'s contribution to a chunk's content hash.
///
/// The handle **and** the frame it holds. Re-hashing on a new frame is what makes the engine look at
/// the handle again: a cached chunk replays finished ops, so a chunk that never missed would draw
/// frame zero forever. What the miss saves is the expensive half — the texture, its bind group and its
/// mip chain are keyed by the handle and survive — while the rebuild itself is one command, one quad.
fn hash_scene_image(
    h: &mut rustc_hash::FxHasher,
    rect: &ResolvedRect,
    image: &crate::scene::scene_image::SceneImage,
    tint: &Color,
    cut: &Option<ImageCut>,
) {
    17u8.hash(h);
    rect_bits(rect).hash(h);
    image.id().get().hash(h);
    image.generation().hash(h);
    cut.map(cut_bits).hash(h);
    color_bits(tint).hash(h);
}

pub fn hash_commands(commands: &[SceneCommand]) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    commands.len().hash(&mut h);
    for cmd in commands {
        match cmd {
            SceneCommand::PushTransform(t) => {
                0u8.hash(&mut h);
                transform_bits(t).hash(&mut h);
            }
            SceneCommand::PopTransform => 1u8.hash(&mut h),
            SceneCommand::PushOffset(p) => {
                2u8.hash(&mut h);
                point_bits(p).hash(&mut h);
            }
            SceneCommand::PopOffset => 3u8.hash(&mut h),
            SceneCommand::PushClip { rect, axes } => {
                4u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                [axes.x, axes.y].hash(&mut h);
            }
            SceneCommand::PopClip => 5u8.hash(&mut h),
            SceneCommand::BeginLayer {
                id,
                rect,
                extent,
                paint,
                mask_cut,
            } => {
                8u8.hash(&mut h);
                id.0.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_paint(paint, &mut h);
                // Where the mask cuts is part of the picture, so it is part of the identity: a layer
                // that moved its cut from the surface to the content draws differently.
                mask_cut.hash(&mut h);
            }
            SceneCommand::EndLayer { id } => {
                9u8.hash(&mut h);
                id.0.hash(&mut h);
            }
            SceneCommand::DrawSurface { rect, extent, paint } => {
                12u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_paint(paint, &mut h);
            }
            SceneCommand::DrawAfterChildren {
                rect,
                extent,
                paint,
            } => {
                15u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_paint(paint, &mut h);
            }
            SceneCommand::DrawImage {
                rect,
                image,
                tint,
                cut,
            } => {
                11u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                image_bits(image).hash(&mut h);
                // Two cuts of one image are two different pixels, the same way two tints are.
                cut.map(cut_bits).hash(&mut h);
                // Two tints of one image are two different pixels, so the hash has to tell them
                // apart or a re-tint would reuse the frame the untinted one encoded.
                color_bits(tint).hash(&mut h);
            }
            SceneCommand::DrawSceneImage {
                rect,
                image,
                tint,
                cut,
            } => hash_scene_image(&mut h, rect, image, tint, cut),
            SceneCommand::DrawPath {
                rect,
                path,
                fill,
                stroke,
            } => {
                16u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                // Allocation identity, exactly like the run: a changed path
                // is always a new allocation.
                (Arc::as_ptr(path) as usize).hash(&mut h);
                fill.as_ref().map(color_bits).hash(&mut h);
                stroke
                    .as_ref()
                    .map(|s| (s.width.to_bits(), color_bits(&s.color), s.dash.map(f32::to_bits)))
                    .hash(&mut h);
            }
            SceneCommand::DrawGlyphs { origin, run, color, shadow } => {
                14u8.hash(&mut h);
                point_bits(origin).hash(&mut h);
                (Arc::as_ptr(run) as usize).hash(&mut h);
                color_bits(color).hash(&mut h);
                // Allocation identity, exactly like the run: a changed shadow
                // is always a new allocation (see `SharedGlyphShadow`).
                shadow.as_ref().map(|s| Arc::as_ptr(s) as usize).hash(&mut h);
            }
        }
    }
    h.finish()
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod command_tests;
