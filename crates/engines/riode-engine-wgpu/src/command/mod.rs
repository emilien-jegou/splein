mod imports {
    pub(super) use crate::clip::ClipStack;
    pub(super) use crate::glyph::atlas::{AtlasEntry, GlyphAtlas};
    pub(super) use crate::glyph::raster::GlyphRasterizer;
    pub(super) use crate::glyph::{quantize_raster_scale, quantize_y};
    pub(super) use crate::image::ImageGpu;
    pub(super) use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};
    pub(super) use riode::foundation::{Color, LayerPaint, Point, ResolvedRect, Transform};
    pub(super) use riode::scene::command::SceneCommand;
    pub(super) use riode::scene::{
        quantize_quarter, PlacedClip, PlacedGlyphs, PlacedImage, PlacedLayer, PlacedMaterial,
        SceneSink,
    };
}

use self::imports::*;

mod batch;
mod draw;
mod sink;
mod text;

pub(crate) use batch::Batch;
pub(crate) use sink::ChunkResources;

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
    },
    /// `after_children` overlay stamped in the current pass.
    AfterChildren {
        region: ResolvedRect,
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
        id: riode::scene::command::LayerId,
        /// The box the layer target must cover (the paint outsets): target
        /// size, clear quad and composite all read it.
        region: ResolvedRect,
        /// The node's own box: the shape geometry resolved against it.
        content: ResolvedRect,
        paint: LayerPaint,
        fresh: bool,
        clear_start: u32,
        clear_count: u32,
        /// Content revision of the layer chunk (0 = uncacheable).
        revision: u64,
        /// Whether the executor may retain and reuse this layer's content.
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
    empty: bool,
}
