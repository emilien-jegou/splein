// Responsibility: The scene's compile transaction — build the frame aside, publish it on success, drop it on an unwind.

use super::Scene;
use super::super::chunk::SceneChunk;

impl Scene {
    /// The list a write lands in: the frame being built while one is, the published list otherwise.
    pub(crate) fn target(&mut self) -> &mut Vec<SceneChunk> {
        if self.compiling {
            &mut self.building
        } else {
            &mut self.chunks
        }
    }

    /// Opens a transactional frame.
    ///
    /// Nothing published is touched: the chunks on screen stay readable and stay the answer to
    /// `Deref` until [`Scene::commit_compile`]. A caller that never commits — because its compile
    /// unwound — calls [`Scene::abandon_compile`], and the previous frame is still there.
    pub fn begin_compile(&mut self) {
        self.building.clear();
        self.compiling = true;
    }

    /// Publishes the frame that was built: last frame's chunks go back to the pool, this frame's
    /// become the scene, and the overlay bookkeeping advances (their pixels are still on screen, so
    /// they are folded into `overlay_prev` rather than dropped, exactly as `clear` did).
    pub fn commit_compile(&mut self) {
        self.compiling = false;
        self.retain_tree();
        self.overlay_damage.clear();
        for chunk in std::mem::take(&mut self.chunks) {
            self.reclaim(chunk);
        }
        std::mem::swap(&mut self.chunks, &mut self.building);
    }

    /// Throws away a frame that unwound: the half-built chunks are dropped with it.
    ///
    /// Their command buffers are *not* pooled. A buffer is pooled only when nothing else holds it,
    /// and the half-built frame is the one thing whose aliasing nobody can vouch for — the point of
    /// the swap is that the failure costs a frame's allocations, not a corrupted pool.
    pub fn abandon_compile(&mut self) {
        self.compiling = false;
        self.building.clear();
    }
}
