// Single responsibility: Collection of discrete, retained display list chunks.

use crate::scene::chunk::{ChunkTag, SceneChunk};
use crate::scene::command::{SceneCommand, hash_commands};
use std::ops::Deref;

/// Display list composed of discrete, bounded drawing chunks.
#[derive(Default, Debug, Clone)]
pub struct Scene {
    /// The chunks, oldest first. Crate-private: appending, draining and taking
    /// `last_mut` have to keep the command pool and the memoized content hash
    /// coherent (`push_chunk` hashes once, `clear` reclaims buffers only when the
    /// chunk is uniquely owned), and a `pub Vec` lets a caller skip both. Reads go
    /// through `Deref<Target = [SceneChunk]>`, which was already the shape every
    /// caller used.
    pub(crate) chunks: Vec<SceneChunk>,
    /// Regions this frame's overlays made dirty: a chunk whose content or bounds differ from what
    /// its producer drew last frame, and one that disappeared. Read by the presenter and unioned
    /// into the frame's damage, so an overlay repaints itself instead of waiting for the tree
    /// underneath to dirty the same pixels. An unchanged overlay banks nothing — a HUD that says
    /// the same thing must not keep its window awake.
    overlay_damage: Vec<crate::foundation::ResolvedRect>,
    /// What the previous frame's overlays were, one entry per producer. Kept across `clear()`,
    /// because the pixels are still on screen when the next frame starts rebuilding the list: this
    /// is the *before* that a recorded overlay is compared against.
    overlay_prev: Vec<OverlayDrawn>,
    /// Pooled command buffers [STAGE0 #10]: Vecs reclaimed from uniquely-owned
    /// (non-retained) chunks on `clear()`, reused for fresh chunks. Capped to
    /// bound peak memory; shared (`Rc`-retained) chunks are never pooled.
    cmd_pool: Vec<Vec<SceneCommand>>,
}

/// What one producer's overlay looked like: enough to tell an unchanged overlay from a moved or
/// edited one without keeping its command stream alive.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OverlayDrawn {
    tag: ChunkTag,
    hash: u64,
    bounds: crate::foundation::ResolvedRect,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            overlay_damage: Vec::new(),
            overlay_prev: Vec::new(),
            cmd_pool: Vec::new(),
        }
    }

    /// Hands out a command buffer, reusing a pooled allocation when available.
    pub fn alloc_commands(&mut self) -> Vec<SceneCommand> {
        self.cmd_pool.pop().unwrap_or_default()
    }

    /// Creates a chunk with a pooled command buffer. Prefer over
    /// `SceneChunk::new` on the compile path so fresh chunks reuse peak
    /// allocation instead of malloc'ing per frame.
    pub fn new_chunk(
        &mut self,
        bounds: crate::foundation::ResolvedRect,
        origin: crate::foundation::Point,
    ) -> SceneChunk {
        SceneChunk::with_commands(bounds, origin, self.alloc_commands())
    }

    pub fn push_chunk(&mut self, mut chunk: SceneChunk) {
        if chunk.is_empty() {
            return;
        }
        // Memoize the content hash exactly once (N4): fresh chunks finalized
        // through `rebase_to_local` already carry it; ad-hoc chunks (built
        // via `Scene::push`, never rebased) get hashed here; replays carry
        // the retained hash. Backends then read instead of re-walking.
        if chunk.content_hash.is_none() {
            chunk.content_hash = Some(hash_commands(&chunk.commands));
        }
        self.chunks.push(chunk);
    }

    /// Opens an overlay pass: forgets last frame's damage and drops last frame's overlay chunks.
    ///
    /// The drop is by tag, not by index — the compile pass may have emitted a different number of
    /// chunks than last frame, so an index would keep or discard the wrong ones.
    pub fn begin_overlays(&mut self) {
        self.overlay_damage.clear();
        self.retain_tree();
    }

    /// Closes an overlay pass: a producer that drew last frame and not this one has been erased, so
    /// the pixels its box covered need repainting by whatever is underneath.
    pub fn end_overlays(&mut self) {
        for drawn in std::mem::take(&mut self.overlay_prev) {
            self.overlay_damage.push(drawn.bounds);
        }
    }

    /// Regions the overlays made dirty this frame, in record order.
    pub fn overlay_damage(&self) -> &[crate::foundation::ResolvedRect] {
        &self.overlay_damage
    }

    /// Appends an extension's overlay chunk, tagged with its producer.
    ///
    /// Damage is banked only when this producer's output changed: same content at the same bounds
    /// as last frame banks nothing (the pixels are already correct), a move or an edit banks both
    /// the rect it left and the rect it now covers.
    pub fn push_overlay(&mut self, producer: u32, mut chunk: SceneChunk) {
        if chunk.is_empty() {
            return;
        }
        chunk.tag = ChunkTag::Overlay(producer);
        if chunk.content_hash.is_none() {
            chunk.content_hash = Some(hash_commands(&chunk.commands));
        }
        let drawn = OverlayDrawn {
            tag: chunk.tag,
            hash: chunk.content_hash.unwrap_or_default(),
            bounds: chunk.bounds,
        };
        let previous = self
            .overlay_prev
            .iter()
            .position(|entry| entry.tag == drawn.tag)
            .map(|index| self.overlay_prev.swap_remove(index));
        match previous {
            Some(previous) => {
                // Either half can change the pixels: new content at the same box, or the same
                // content somewhere else. Both leave the old rect to repaint.
                if previous.hash != drawn.hash || previous.bounds != drawn.bounds {
                    self.overlay_damage.push(previous.bounds);
                    self.overlay_damage.push(drawn.bounds);
                }
            }
            None => self.overlay_damage.push(drawn.bounds),
        }
        self.push_chunk(chunk);
    }

    /// Removes every overlay chunk, remembering what each one drew so the next frame can tell an
    /// unchanged overlay from a changed one.
    fn retain_tree(&mut self) {
        let mut dropped: Vec<usize> = Vec::new();
        for (index, chunk) in self.chunks.iter().enumerate() {
            if !chunk.tag.is_tree() {
                dropped.push(index);
            }
        }
        for index in dropped.into_iter().rev() {
            let chunk = self.chunks.remove(index);
            self.overlay_prev.push(OverlayDrawn {
                tag: chunk.tag,
                hash: chunk.content_hash.unwrap_or_default(),
                bounds: chunk.bounds,
            });
            self.reclaim(chunk);
        }
    }

    /// Appends a command to the active chunk, creating one if empty.
    pub fn push(&mut self, cmd: SceneCommand) {
        if self.chunks.is_empty() {
            let buf = self.alloc_commands();
            self.chunks.push(SceneChunk::with_commands(
                crate::foundation::ResolvedRect::ZERO,
                crate::foundation::Point::ZERO,
                buf,
            ));
        }
        self.chunks.last_mut().unwrap().push(cmd);
    }

    pub fn clear(&mut self) {
        // Overlays are folded into `overlay_prev` rather than dropped: they were painted last
        // frame and are still on the screen this frame's compile is rebuilding behind.
        self.retain_tree();
        self.overlay_damage.clear();
        for chunk in std::mem::take(&mut self.chunks) {
            self.reclaim(chunk);
        }
    }

    /// Returns a chunk's command buffer to the pool when nothing else holds it.
    ///
    /// `Arc::get_mut` succeeds only when no retained clone (node state, backend caches) references
    /// the stream, so a pooled buffer can never alias a live chunk. Capped so peak memory stays
    /// bounded.
    fn reclaim(&mut self, chunk: SceneChunk) {
        if chunk.commands.len() < 8 {
            return;
        }
        let mut rc = chunk.commands;
        if let Some(buf) = std::sync::Arc::get_mut(&mut rc) {
            if self.cmd_pool.len() < 32 {
                // Reclaim capacity only: the buffer still holds this frame's commands, so clear
                // it — the next chunk must start empty, never with stale commands appended.
                let mut buf = std::mem::take(buf);
                buf.clear();
                self.cmd_pool.push(buf);
            }
        }
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

impl Scene {
    /// One chunk, mutably — for a caller that is editing the scene it was handed.
    ///
    /// The memoized content hash is cleared rather than recomputed: a chunk
    /// edited in place is no longer the chunk that was hashed, so the next reader
    /// must hash what is there now. This is deliberately the *only* mutable door
    /// besides `push`/`push_chunk`/`clear`: appending to the vector and draining
    /// it are what keep the command pool and the hash coherent, and a
    /// `pub Vec<SceneChunk>` let any caller skip both.
    pub fn chunk_mut(&mut self, index: usize) -> Option<&mut SceneChunk> {
        let chunk = self.chunks.get_mut(index)?;
        chunk.content_hash = None;
        Some(chunk)
    }
}

impl Deref for Scene {
    type Target = [SceneChunk];
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        &self.chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reason the field is private: a chunk edited around the append path is
    /// not the chunk whose commands were hashed, so the memoized hash has to go.
    #[test]
    fn an_edited_chunk_loses_its_memoized_hash() {
        let mut scene = Scene::new();
        let mut chunk = scene.new_chunk(
            crate::foundation::ResolvedRect::ZERO,
            crate::foundation::Point::ZERO,
        );
        chunk.push(SceneCommand::PopTransform);
        scene.push_chunk(chunk);
        assert!(scene[0].content_hash.is_some(), "appending hashes once");

        scene.chunk_mut(0).expect("the chunk just pushed").fresh = false;

        assert!(
            scene[0].content_hash.is_none(),
            "an edited chunk must be hashed again, not reported as the old content"
        );
    }

    #[test]
    fn there_is_no_door_to_a_chunk_that_is_not_there() {
        let mut scene = Scene::new();
        assert!(scene.chunk_mut(0).is_none());
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> crate::foundation::ResolvedRect {
        crate::foundation::ResolvedRect::new(x, y, w, h)
    }

    /// A chunk with one command, so its content hash is a real one.
    fn overlay_chunk(bounds: crate::foundation::ResolvedRect) -> SceneChunk {
        let mut chunk = SceneChunk::new(bounds, crate::foundation::Point::ZERO);
        chunk.push(SceneCommand::PopTransform);
        chunk
    }

    /// An overlay that drew the same thing in the same place did not change any pixel, so it must
    /// not damage the frame it re-recorded in.
    #[test]
    fn an_unchanged_overlay_banks_no_damage() {
        let mut scene = Scene::new();
        scene.push_overlay(3, overlay_chunk(rect(10.0, 10.0, 40.0, 20.0)));
        scene.end_overlays();
        assert!(
            !scene.overlay_damage().is_empty(),
            "the first frame painted something new"
        );

        scene.begin_overlays();
        scene.push_overlay(3, overlay_chunk(rect(10.0, 10.0, 40.0, 20.0)));
        scene.end_overlays();

        assert!(
            scene.overlay_damage().is_empty(),
            "an unchanged overlay damaged the frame again"
        );
    }

    /// A moved overlay leaves pixels behind: both rects are dirty, not just where it went.
    #[test]
    fn a_moved_overlay_banks_the_rect_it_left_and_the_rect_it_covers() {
        let mut scene = Scene::new();
        scene.push_overlay(1, overlay_chunk(rect(0.0, 0.0, 10.0, 10.0)));
        scene.end_overlays();

        scene.begin_overlays();
        scene.push_overlay(1, overlay_chunk(rect(50.0, 0.0, 10.0, 10.0)));
        scene.end_overlays();

        assert_eq!(
            scene.overlay_damage(),
            &[rect(0.0, 0.0, 10.0, 10.0), rect(50.0, 0.0, 10.0, 10.0)]
        );
    }

    /// A producer that stops drawing has erased itself, and nothing in the tree changed under it.
    #[test]
    fn a_vanished_overlay_banks_its_box() {
        let mut scene = Scene::new();
        scene.push_overlay(7, overlay_chunk(rect(4.0, 4.0, 8.0, 8.0)));
        scene.end_overlays();

        scene.begin_overlays();
        scene.end_overlays();

        assert_eq!(scene.overlay_damage(), &[rect(4.0, 4.0, 8.0, 8.0)]);
        assert!(scene.is_empty(), "the overlay chunk is gone");
    }

    /// The lifecycle is the tag's, not an index's: tree chunks survive the drop whatever the
    /// compile pass emitted before or after them.
    #[test]
    fn the_drop_takes_overlays_and_leaves_the_tree() {
        let mut scene = Scene::new();
        scene.push_chunk(overlay_chunk(rect(0.0, 0.0, 4.0, 4.0)));
        scene.push_overlay(0, overlay_chunk(rect(0.0, 0.0, 2.0, 2.0)));
        scene.end_overlays();

        scene.begin_overlays();

        assert_eq!(scene.len(), 1, "one tree chunk left");
        assert!(scene[0].tag.is_tree());
    }

    /// A compiled frame clears the list, but the overlay it was painting is still on screen: its
    /// record survives so the next frame can compare against it.
    #[test]
    fn a_clear_keeps_what_the_overlay_drew() {
        let mut scene = Scene::new();
        scene.push_overlay(2, overlay_chunk(rect(3.0, 3.0, 6.0, 6.0)));
        scene.end_overlays();

        scene.clear();
        scene.begin_overlays();
        scene.end_overlays();

        assert_eq!(
            scene.overlay_damage(),
            &[rect(3.0, 3.0, 6.0, 6.0)],
            "a cleared frame forgot the overlay it had painted"
        );
    }
}
