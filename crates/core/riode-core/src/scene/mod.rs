//! Backend-agnostic display list: what to paint, where, in what order.
//!
//! The compile pass ([`crate::pipeline`]) translates the retained tree into a [`Scene`]
//! — a flat list of [`SceneChunk`]s, each a bounded slice of [`SceneCommand`]s with a
//! placement transform and clips. Backends (`riode-tiny-skia`, `riode-wgpu`) replay
//! these chunks without knowing what a node is. That ignorance is the backend boundary:
//! everything tree-shaped stays on this side of it.
//!
//! # The command vocabulary
//!
//! Two kinds, and the distinction matters for diagnostics: `Draw*`
//! ([`SceneCommand::DrawGlyphs`], `DrawImage`) paint
//! pixels; `Push*`/`Pop*`/`BeginLayer`/`EndLayer` are chunk framing (offsets, clips,
//! opacity, isolation). `commands_emitted` counts drawing commands only — framing is
//! overhead, not work.
//!
//! # Showcase
//!
//! Custom [`Primitive`](crate::tree::Primitive)s paint by emitting commands, not pixels:
//!
//! ```ignore
//! use riode::prelude::*;
//! use riode::scene::{PaintContext, SceneCommand};
//! use riode::foundation::{Point, ResolvedRect};
//!
//! struct Crosshair;
//! impl Primitive for Crosshair {
//!     fn measure(&self, _: Constraints) -> IntrinsicSize {
//!         IntrinsicSize::of(Px::from(20.0), Px::from(20.0))
//!     }
//!     fn paint(&self, ctx: &mut PaintContext, bounds: ResolvedRect) {
//!         // Placement, clipping, and culling are the chunk's problem;
//!         // here you just describe marks in local coordinates.
//!         // Custom primitives draw via the context methods.
//!     }
//! }
//! ```
//!
//! [`PaintContext`] is also the scope for `with_transform` / `with_clip` nesting, and
//! [`ImageSource::from_rgba8`] is the pixel payload the `image()` builder carries.
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`scene`] | [`Scene`]: the per-frame chunk list (cleared + rebuilt each compile) |
//! | [`chunk`] | [`SceneChunk`]: bounds, placement, clips, retained-cache identity |
//! | [`command`] | [`SceneCommand`], [`command::LayerId`], `hash_commands` (allocation-identity content hashing for chunk reuse) |
//! | [`context`] | [`PaintContext`]: the emit API custom primitives see |
//! | [`image`] | [`ImageSource`]: the retained asset handle |
//! | [`tiles`] / [`chunk_index`] | [`tiles::TileMask`]: tile damage mask; [`chunk_index::TileChunkIndex`]: chunk spatial index |
//!
//! # Pitfalls
//!
//! - Chunks are chunk-*local*: streams are rebased to `(0,0)` with placement hoisted
//!   into `abs_origin` + `placement`. Reading a command's rect as screen coordinates
//!   is wrong — apply placement first (which is exactly what moved-chunk reuse relies on).
//! - `hash_commands` hashes shared payloads (`GlyphRun` and image bytes) by
//!   *allocation identity*: same pixels, new allocation → new hash → re-encode. If your
//!   cache hit rate looks wrong, look for per-frame reallocations first.

pub mod chunk;
pub mod command;
pub mod context;
pub mod glyph;
pub mod glyph_shadow;
pub mod image;
pub mod scene_image;
#[allow(clippy::module_inception)]
pub mod scene;
pub mod settle;
pub mod sink;
pub mod snap;
pub mod stack;
pub mod chunk_index;
pub mod tiles;

pub use chunk::SceneChunk;
pub use command::{LayerId, SceneCommand};
pub use context::PaintContext;
pub use glyph::{FontData, FontRef, FontVariation, GlyphLine, GlyphPoint, GlyphRun};
pub use image::ImageSource;
pub use scene_image::{SceneImage, SceneImageId};
pub use scene::Scene;
pub use settle::RectSettle;
pub use sink::{
    chunk_base, lower_chunk, sink_ignored_counts, GlyphRaster, PlacedClip, PlacedGlyphs,
    PlacedImage, PlacedPath, PlacedLayer, PlacedMaterial, PlacedSceneImage, SceneSink,
    SinkDiagnostics,
};
pub use snap::GLYPH_QUANTA_Y;
pub use snap::{
    align_device_rect, align_to_device, has_scale_or_skew, integerize_damage, quantize_quarter,
    quantize_y,
};
pub use stack::SceneStack;
