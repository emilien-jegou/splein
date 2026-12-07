// Single responsibility: Discrete bounded slice of display list commands.

#![allow(clippy::arc_with_non_send_sync)] // Retained immutable chunks are shared between frame stages.

use crate::foundation::{Point, ResolvedRect, Transform};
use crate::scene::command::{LayerId, SceneCommand};
use smallvec::SmallVec;
use std::sync::Arc;

/// A clip rectangle in absolute screen space. Clips are square — `radius`
/// was purged with the legacy paint path.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct InheritedClip {
    pub rect: ResolvedRect,
}

/// Clips a chunk inherits from ancestors, already expressed in absolute screen space.
///
/// A chunk is replayed on its own, so an ancestor clip is not "still active" when the
/// chunk's commands run. These are re-pushed at the top of every chunk whose subtree
/// crosses a chunk boundary, which is what keeps a clipped parent's contents clipped.
pub type InheritedClips = SmallVec<[InheritedClip; 2]>;

/// Who produced a chunk.
///
/// The compile pass emits `Tree` chunks, one per layout boundary or layer; an extension's
/// overlay is a chunk with none of that history — no node, no retained raster, appended after the
/// frame compiled. Tagging says so, so the overlay's lifecycle is its own: `Scene::drop_overlays`
/// removes exactly the tagged chunks and banks their bounds as damage, instead of truncating the
/// display list at an index that a different chunk count invalidates.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ChunkTag {
    /// Emitted by the compile pass from the retained tree.
    #[default]
    Tree,
    /// Recorded by an extension through `OverlayPainter`, `id` naming the producer.
    Overlay(u32),
}

impl ChunkTag {
    /// Whether this chunk belongs to the tree rather than to an overlay.
    pub fn is_tree(self) -> bool {
        matches!(self, Self::Tree)
    }
}

/// A discrete, bounded slice of drawing commands belonging to a layout boundary or layer.
///
/// Coordinate contract (chunk-local emission):
/// - `commands` are expressed relative to the chunk origin: the root frame's
///   offset is rebased to `(0,0)`, so replaying the stream paints the chunk as
///   if its origin sat at the screen origin.
/// - `abs_origin` + `placement` locate it: consumers apply
///   `translate(abs_origin) * placement` around the stream. `placement` is the
///   stacking-context root's own effective transform, hoisted out of the stream
///   so a transform-only motion changes placement without touching content.
/// - `inherited_clips` stay ABSOLUTE: they are placement-time state applied by
///   the consumer around the placed stream, never baked into commands.
/// - `bounds` stays ABSOLUTE: spatial index for damage/viewport culling.
/// - `fresh` tells consumers whether content was recompiled this frame
///   (`true`) or replayed from cache (`false`).
#[derive(Clone, Debug, Default)]
pub struct SceneChunk {
    pub bounds: ResolvedRect,
    /// Who emitted this chunk: the compile pass or an overlay producer.
    pub tag: ChunkTag,
    pub abs_origin: Point,
    /// Generational node identity that produced this chunk, for frame tracing.
    pub trace_owner: Option<u64>,
    /// Shared command stream: replaying a cached chunk bumps a refcount
    /// instead of deep-cloning every command each frame. Mutated only while
    /// compiling a fresh chunk (uniquely owned then); `make_mut` keeps a
    /// correct copy-on-write fallback if that ever changes.
    pub commands: Arc<Vec<SceneCommand>>,
    pub layer_id: Option<LayerId>,
    /// Ancestor clips baked into this chunk's command list, kept for cache validation.
    pub inherited_clips: InheritedClips,
    /// Stacking-root effective transform, hoisted out of the command stream.
    pub placement: Transform,
    /// Whether commands were recompiled this frame (vs replayed from cache).
    pub fresh: bool,
    /// Whether any content with settle behavior lives in this chunk's stream. The settle
    /// offset is baked into the commands, so a replay is only valid while
    /// every run in here sits on its rounded baseline — otherwise the
    /// chunk must re-emit and re-observe on live positions.
    pub has_glyph_runs: bool,
    /// AND of every run's settle verdict at bake time. Only meaningful
    /// when `has_glyph_runs`; vacuous `true` otherwise so content-free
    /// chunks replay freely.
    pub settled: bool,
    /// Content hash memoized at finalization (N4): backends read this
    /// instead of re-walking the stream per frame per tile. `None` means
    /// unhashed (hand-built chunks); `push_chunk` fills it exactly once,
    /// clones carry it, and any `push` clears it.
    pub content_hash: Option<u64>,
    /// Whether this bake includes every descendant the compile visited. The
    /// viewport cull (compile/hierarchy.rs) decides visibility against the
    /// bake-time viewport; a replay translates the stream without re-running
    /// that decision, so an incomplete bake must never replay — a scrolled
    /// ancestor carries culled-out content into view and it would stay
    /// missing forever. The next fresh emit re-runs the cull on live
    /// positions: still-hidden descendants cull again (the chunk stays
    /// incomplete and re-emits), a fully-visible bake replaces the chunk and
    /// clears the flag.
    pub content_complete: bool,
}

impl SceneChunk {
    pub fn new(bounds: ResolvedRect, abs_origin: Point) -> Self {
        Self {
            bounds,
            tag: ChunkTag::Tree,
            abs_origin,
            trace_owner: None,
            commands: Arc::new(Vec::new()),
            layer_id: None,
            inherited_clips: InheritedClips::new(),
            placement: Transform::IDENTITY,
            fresh: true,
            content_hash: None,
            has_glyph_runs: false,
            settled: true,
            content_complete: true,
        }
    }

    pub fn with_commands(
        bounds: ResolvedRect,
        abs_origin: Point,
        commands: Vec<SceneCommand>,
    ) -> Self {
        Self {
            bounds,
            tag: ChunkTag::Tree,
            abs_origin,
            trace_owner: None,
            commands: Arc::new(commands),
            layer_id: None,
            inherited_clips: InheritedClips::new(),
            placement: Transform::IDENTITY,
            fresh: true,
            content_hash: None,
            has_glyph_runs: false,
            settled: true,
            content_complete: true,
        }
    }

    pub fn with_layer(bounds: ResolvedRect, abs_origin: Point, layer_id: LayerId) -> Self {
        Self {
            bounds,
            tag: ChunkTag::Tree,
            abs_origin,
            trace_owner: None,
            commands: Arc::new(Vec::new()),
            layer_id: Some(layer_id),
            inherited_clips: InheritedClips::new(),
            placement: Transform::IDENTITY,
            fresh: true,
            content_hash: None,
            has_glyph_runs: false,
            settled: true,
            content_complete: true,
        }
    }

    /// Rebases the root frame offset to chunk-local `(0,0)`.
    ///
    /// The first `PushOffset` in the stream is the stacking root's absolute
    /// origin by construction; nested offsets are already parent-relative.
    /// Called once at chunk finalization, before caching. Memoizes the
    /// content hash: the stream is complete here, so backends never re-walk
    /// it for an unchanged chunk.
    /// Answers whether the stream had the anchor the rebase needs.
    ///
    /// A chunk whose commands carry no `PushOffset` cannot be placed relative to
    /// its origin — the distance is simply not in the stream — and the version of
    /// this that returned nothing kept the *old* hash while the geometry it
    /// described was no longer where the chunk would be painted. So the failure
    /// is not only reported, it is made uncacheable: no anchor means no memoized
    /// hash, and the backend re-walks the chunk instead of reusing an entry that
    /// claims to be something else.
    pub fn rebase_to_local(&mut self) -> bool {
        let (ox, oy) = (self.abs_origin.x, self.abs_origin.y);
        let mut anchored = false;
        for cmd in Arc::make_mut(&mut self.commands).iter_mut() {
            if let SceneCommand::PushOffset(p) = cmd {
                p.x -= ox;
                p.y -= oy;
                anchored = true;
                break;
            }
        }
        self.content_hash = anchored.then(|| super::command::hash_commands(&self.commands));
        anchored
    }

    #[inline(always)]
    pub fn push(&mut self, cmd: SceneCommand) {
        Arc::make_mut(&mut self.commands).push(cmd);
        // Any mutation voids the memoized hash (recomputed at finalization).
        self.content_hash = None;
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

#[cfg(test)]
#[path = "chunk_tests.rs"]
mod tests;
