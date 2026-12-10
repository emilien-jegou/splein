// Single responsibility: Backend-agnostic display list drawing commands.

use crate::foundation::{
    ClipAxes, Color, ImageCut, LayerPaint, Pass, Point, ResolvedRect, Transform,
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
    /// A surface chain stamped as one direct draw (no isolation needed —
    /// see [`LayerPaint::requires_isolation`]). Isolation chains keep
    /// `BeginLayer`/`EndLayer`.
    DrawSurface {
        rect: ResolvedRect,
        extent: ResolvedRect,
        paint: LayerPaint,
    },
    /// A vector path, in the node's local coordinates, painted as a fill
    /// and an optional stroke. The path rides behind an `Arc` like a glyph
    /// run: immutable, shared by identity. The engines rasterize it; one
    /// that has no path stage yet falls back to the sink's
    /// ignore-with-warning default, like glyphs.
    DrawPath {
        rect: ResolvedRect,
        path: Arc<crate::foundation::path::PathData>,
        fill: Color,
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
            } => {
                8u8.hash(&mut h);
                id.0.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_chain(paint.underlay.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.shape.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.surface.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.after_children.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.composite.as_ref().map(|c| &c.passes), &mut h);
            }
            SceneCommand::EndLayer { id } => {
                9u8.hash(&mut h);
                id.0.hash(&mut h);
            }
            SceneCommand::DrawSurface { rect, extent, paint } => {
                12u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_chain(paint.underlay.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.shape.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.surface.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.after_children.as_ref().map(|c| &c.passes), &mut h);
                hash_chain(paint.composite.as_ref().map(|c| &c.passes), &mut h);
            }
            SceneCommand::DrawAfterChildren {
                rect,
                extent,
                paint,
            } => {
                15u8.hash(&mut h);
                rect_bits(rect).hash(&mut h);
                rect_bits(extent).hash(&mut h);
                hash_chain(paint.after_children.as_ref().map(|c| &c.passes), &mut h);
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
                cut.map(|cut| {
                    (
                        rect_bits(&cut.box_rect),
                        cut.corners.map(f32::to_bits),
                        cut.exponent.to_bits(),
                    )
                })
                .hash(&mut h);
                // Two tints of one image are two different pixels, so the hash has to tell them
                // apart or a re-tint would reuse the frame the untinted one encoded.
                color_bits(tint).hash(&mut h);
            }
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
                color_bits(fill).hash(&mut h);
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

/// Bit-stable identity of a placement transform, for fragment cache keys.
pub fn transform_bits(t: &Transform) -> [u32; 6] {
    [
        t.a.to_bits(),
        t.b.to_bits(),
        t.c.to_bits(),
        t.d.to_bits(),
        t.tx.to_bits(),
        t.ty.to_bits(),
    ]
}

/// Presence + allocation identity of one stage chain, for cache keys.
///
/// Pointer identity is safe here because every consumer of this hash retains
/// the chain: `SceneChunk` (retained chunks) keeps the command stream, and the
/// material/effect caches keep a `LayerPaint` clone. A live cached entry pins
/// its pointer, so a different chain can never be allocated at that address
/// while the entry exists (no ABA).
/// Hashes a paint chain: the allocation that *carries* the payload, plus each pass's revision.
///
/// The first version of this hashed only the program descriptor — body, lane count, needs, blend,
/// space — so that a chain rebuilt from the same programs reused a retained chunk. That was a wrong
/// key, not a better one: `Fill::solid(red)` and `Fill::solid(blue)` share a descriptor and differ
/// only in their uniforms, so the two merged under one key and a retained layer served the old
/// colour. A retained-texture regression test caught it, which is the only reason it is not in a
/// release.
///
/// The address is the payload's identity for every pass that has not declared a better one, and it
/// is sound because a cached chunk holds the stream it was keyed on (see `CachedChunk::retained`).
/// [`Pass::revision`] closes the hole that pure address identity could not: a pass whose uniforms
/// read state behind a `Cell`, a signal or any other handle changes nothing about its address, so
/// before this it could replay stale uniforms forever.
///
/// Fully structural identity needs each pass's *evaluated* uniforms, which means asking every pass
/// for them against the geo the renderer will use — work that belongs with the passes, not with this
/// function. Until a pass can answer that, hashing its descriptor alone is a collision waiting for
/// the first two colours.
fn hash_chain<P>(chain: Option<&Arc<Vec<P>>>, h: &mut impl Hasher)
where
    P: std::ops::Deref<Target = dyn Pass>,
{
    match chain {
        None => 0u8.hash(h),
        Some(passes) => {
            1u8.hash(h);
            passes.len().hash(h);
            for pass in passes.iter() {
                let pass: &dyn Pass = &**pass;
                (pass as *const dyn Pass).hash(h);
                pass.revision().hash(h);
                // The descriptor still contributes: a zero-sized pass has no payload and therefore
                // no address of its own, so what distinguishes two of them is what they declare.
                let body = pass.body();
                (body.as_ptr() as usize).hash(h);
                body.len().hash(h);
                pass.param_lanes().hash(h);
                pass.needs().bits().hash(h);
                pass.blend_mode().hash(h);
            }
        }
    }
}

fn point_bits(p: &Point) -> [u32; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

fn rect_bits(r: &ResolvedRect) -> [u32; 4] {
    [
        r.x.to_bits(),
        r.y.to_bits(),
        r.width.to_bits(),
        r.height.to_bits(),
    ]
}

fn color_bits(c: &Color) -> [u32; 4] {
    [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]
}

fn image_bits(img: &ImageSource) -> [usize; 3] {
    [
        Arc::as_ptr(&img.data) as usize,
        img.width as usize,
        img.height as usize,
    ]
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod command_tests;
