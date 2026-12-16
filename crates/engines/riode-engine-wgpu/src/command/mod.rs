mod imports {
    pub(super) use crate::clip::ClipStack;
    pub(super) use crate::counts;
    pub(super) use crate::glyph::atlas::{AtlasEntry, Coverage, GlyphAtlas, SlotKey};
    pub(super) use crate::glyph::raster::{GlyphKey, GlyphRasterizer};
    #[cfg(test)]
    pub(super) use crate::glyph::Ink;
    pub(super) use crate::glyph::{quantize_raster_scale, quantize_y, GlyphBitmap};
    pub(super) use crate::image::ImageGpu;
    pub(super) use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};
    pub(super) use crate::texel::{self, Rounding};
    pub(super) use riode_core::foundation::{Color, ImageCut, LayerPaint, Point, ResolvedRect, Transform};
    pub(super) use riode_core::foundation::path::{
        fill_triangles, stroke_triangles, stroke_triangles_dashed, FillRule, Ribbon,
    };
    pub(super) use riode_core::scene::command::SceneCommand;
    pub(super) use riode_core::scene::{
        quantize_quarter, PlacedClip, PlacedGlyphs, PlacedImage, PlacedLayer, PlacedMaterial,
        PlacedSceneImage,
        PlacedPath, SceneSink,
    };
    pub(super) use riode_core::scene::glyph_shadow::GlyphShadow;
    pub(super) use riode_core::scene::glyph::FontRef;
}

use self::imports::*;

#[path = "batch_tests.rs"]
#[cfg(test)]
mod batch_tests;

#[path = "text_tests.rs"]
#[cfg(test)]
mod text_tests;

#[path = "sink_tests.rs"]
#[cfg(test)]
mod sink_tests;

#[path = "path_tile_tests.rs"]
#[cfg(test)]
mod path_tile_tests;

mod batch;
mod path_tile;
mod draw;
mod sink;
mod text;

pub(crate) use batch::{Batch, RunSegment};
pub(crate) use sink::ChunkResources;

/// Where one instance of a stamp sits: the box the draw must cover, and the node's own box
/// inside it.
///
/// The two rectangles a `SurfaceDirect` op has always carried, named as a pair because a stamp is
/// exactly the pair and nothing else: its programme and its payload are the paint, so an instance
/// lane is a list of these under one paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    /// The box the stamp must cover (the paint outsets).
    pub(crate) region: ResolvedRect,
    /// The node's own box: the shape geometry resolved against it.
    pub(crate) content: ResolvedRect,
}

/// The placements one stamp draws beyond its own box, when several surfaces of one programme were
/// grouped into it — by the emitter as it wrote the stream, or by the planner across an op between.
///
/// `None` on the ordinary path — a surface that is its own draw, which is every surface when nothing
/// shares a paint — so grouping costs the frame nothing when it does not happen.
pub(crate) type Placements = std::sync::Arc<[Placement]>;

impl Op {
    /// Every placement this op draws, its own box first.
    ///
    /// One iterator for the two shapes a surface op has: the ordinary single stamp, and a planned
    /// batch. A reader that asks "where does this draw land" gets both the same way, so none of them
    /// can be written against one shape and silently skip the other.
    pub(crate) fn placements<'a>(
        region: &'a ResolvedRect,
        content: &'a ResolvedRect,
        rest: Option<&'a [Placement]>,
    ) -> impl Iterator<Item = Placement> + 'a {
        std::iter::once(Placement {
            region: *region,
            content: *content,
        })
        .chain(rest.unwrap_or_default().iter().copied())
    }
}

/// One draw op over the base, glyph, image, or layer-composite vertex buffers.
#[derive(Clone)]
pub(crate) enum Op {
    /// Opaque base-color quads repainting the damaged area on partial
    /// frames. Always emitted first; drawn with blending disabled so they
    /// replace stale pixels instead of blending over them.
    BaseQuads { start: u32, count: u32 },
    /// One textured quad; `bind` indexes the batch's `image_binds`
    /// (each image has its own texture, so ops never merge).
    Images {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        bind: u32,
    },
    /// A non-isolated material chain stamped as one composed-shader draw
    /// straight into the current pass. The layer pair (`BeginLayer`/
    /// `EndLayer`) is reserved for chains whose semantics demand isolation.
    SurfaceDirect {
        /// The box the stamp must cover (the paint outsets).
        region: ResolvedRect,
        /// The node's own box: the shape geometry resolved against it.
        content: ResolvedRect,
        paint: LayerPaint,
        scissor: Option<ResolvedRect>,
        /// The other boxes one draw stamps: the instance lane, filled by the emitter while the
        /// stream is being written (`batch/fold.rs`) and by the planner for what it can see across
        /// an op in between (`.plan/run.rs`). See [`Op::placements`].
        instances: Option<Placements>,
    },
    /// One tessellated vector path: CPU ear-clip fill plus stroke ribbon,
    /// already transformed to device px, drawn with the alpha-blended rect
    /// pipeline (same vertex layout and shader as the base quads; the path's
    /// geometry arrives as triangles, not a quad).
    Path {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
    },
    /// `after_children` overlay stamped in the current pass.
    Chain {
        /// The box the stamp must cover (the paint outsets).
        region: ResolvedRect,
        /// The node's own box: the overlay's geometry resolved against it.
        content: ResolvedRect,
        paint: LayerPaint,
        scissor: Option<ResolvedRect>,
    },
    Glyphs {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        /// True when the current transform needs bilinear filtering
        /// (scale/skew/rotation); translation-only uses nearest.
        linear: bool,
        /// Glyph atlas page the vertices sample from.
        page: u16,
    },
    /// Opens an offscreen layer carrying the node's paint bundle.
    BeginLayer {
        /// Stable layer identity for the retained raster cache.
        id: riode_core::scene::command::LayerId,
        /// The box the layer target must cover (the paint outsets): target
        /// size, clear quad and composite all read it.
        region: ResolvedRect,
        /// The node's own box: the shape geometry resolved against it.
        content: ResolvedRect,
        /// What this layer's mask is cut against: its own surface, or everything the layer
        /// produced. Decided by the tree, which is the only thing that knows whether the layer has
        /// children.
        mask_cut: riode_core::scene::command::MaskCut,
        /// The clip the layer was emitted under, device space: `chunk ∩ damage` on a repaint,
        /// absent when nothing was clipped. It is what lets the executor drop the whole layer —
        /// its clear, its capture and its composite — when the box it paints into and the clip it
        /// would paint under do not meet, which is the repaint unit being the layer rather than
        /// the chunk (II.5).
        scissor: Option<ResolvedRect>,
        paint: LayerPaint,
        fresh: bool,
        clear_start: u32,
        clear_count: u32,
        /// Content revision of the layer chunk (0 = uncacheable).
        revision: u64,
        /// The layer's ordinal inside its chunk: the discriminator that gives a *nested* layer
        /// an identity of its own. The chunk's id names one layer, and a chunk can open more
        /// (a card inside a card), so the pair is the cache key.
        ordinal: u32,
        /// Whether the executor may retain and reuse this layer's content or composite.
        cacheable: bool,
    },
    /// Closes the innermost layer: draws overlay before close, and
    /// composites through the effect shader onto the parent.
    EndLayer {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        /// The box the composite must cover; mirrors its `BeginLayer`.
        region: ResolvedRect,
        /// The node's own box: the shape geometry resolved against it.
        content: ResolvedRect,
        paint: LayerPaint,
    },
}

/// Identity of a layer for the caches: the chunk that owns its content, and its ordinal there.
///
/// A chunk's `layer_id` names exactly one layer, and the retained composite cache was keyed on
/// it, which is why a *nested* effect layer could never be retained: it has no id the cache
/// could hold it under. The ordinal — the position of its `BeginLayer` among the layers of that
/// chunk — is stable for as long as the chunk is, which is the same guarantee the revision makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LayerKey {
    pub(crate) id: riode_core::scene::command::LayerId,
    pub(crate) ordinal: u32,
}

/// One open layer, emission-side: the offscreen region and its paint bundle.
/// `empty` marks a degenerate (zero-area) layer: no ops are emitted for it,
/// begin or end, so the op stream stays balanced and the executor's layer
/// stack stays in sync. Without this, a zero-area layer (e.g. an invisible
/// scrollbar thumb at scroll rest) opened a dangling executor entry that
/// never composited — blanking every frame after the first.
pub(super) struct LayerStackEntry {
    region: ResolvedRect,
    content: ResolvedRect,
    paint: LayerPaint,
    /// What the layer's mask is cut against, for the composite this entry ends with.
    mask_cut: riode_core::scene::command::MaskCut,
    empty: bool,
}
