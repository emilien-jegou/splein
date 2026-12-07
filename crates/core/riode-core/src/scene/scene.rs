// Single responsibility: Collection of discrete, retained display list chunks.

use crate::scene::chunk::SceneChunk;
use crate::scene::command::SceneCommand;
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
    /// Pooled command buffers [STAGE0 #10]: Vecs reclaimed from uniquely-owned
    /// (non-retained) chunks on `clear()`, reused for fresh chunks. Capped to
    /// bound peak memory; shared (`Rc`-retained) chunks are never pooled.
    cmd_pool: Vec<Vec<SceneCommand>>,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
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
            chunk.content_hash = Some(super::command::hash_commands(&chunk.commands));
        }
        self.chunks.push(chunk);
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
        // Reclaim uniquely-owned command buffers: `Rc::get_mut` succeeds only
        // when no retained clone (node state, backend caches) references the
        // stream, so pooled Vecs can never alias live chunks. Cap the pool.
        for chunk in self.chunks.drain(..) {
            if chunk.commands.len() < 8 {
                continue;
            }
            let mut rc = chunk.commands;
            if let Some(buf) = std::sync::Arc::get_mut(&mut rc) {
                if self.cmd_pool.len() < 32 {
                    // Reclaim capacity only: the buffer still holds this
                    // frame's commands, so clear it — the next chunk must
                    // start empty, never with stale commands appended.
                    let mut buf = std::mem::take(buf);
                    buf.clear();
                    self.cmd_pool.push(buf);
                }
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
}
