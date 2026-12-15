// Responsibility: The frame's node-retention writes, logged so an abandoned compile can put them back.

use super::imports::*;

/// What this frame wrote into nodes' `retained_chunk`, with what was there before.
///
/// Retention is a *frame* fact — a node's retained chunk says "this is what the scene shows of me" —
/// so it cannot be published before the scene is. It used to be written the moment a chunk was
/// built, which meant an unwind left nodes pointing at chunks of a frame that never reached the
/// screen and the next compile replayed them (`resolve_replay` reads exactly this field). The log is
/// one entry per rebuilt chunk and one clone of the chunk it replaced, which is the same order of
/// cost as the write itself: an `Arc` bump and a struct copy.
#[derive(Default)]
pub(crate) struct RetentionLog {
    writes: Vec<(NodeId, Option<SceneChunk>)>,
}

impl RetentionLog {
    /// Stores `chunk` as `node`'s retained chunk, remembering what it replaced.
    pub(crate) fn publish(&mut self, arena: &mut TreeArena, node: NodeId, chunk: SceneChunk) {
        let slot = &mut arena.state_mut(node).scene.retained_chunk;
        let previous = slot.replace(chunk);
        self.writes.push((node, previous));
    }

    /// Drops `node`'s retained chunk, remembering what it held.
    ///
    /// The counterpart of [`Self::publish`] for a node whose chunk this frame refuses: a root the
    /// viewport culled, or one whose bake the cull truncated. Both leave a chunk that describes
    /// content the node no longer has, and a chunk nobody will refresh until the node is visible
    /// again — so it goes, and the frame that can see the node pays one cold bake.
    pub(crate) fn release(&mut self, arena: &mut TreeArena, node: NodeId) {
        // State, not the node: this is called once per root the viewport culled — 7 963 of them on an
        // 8 000-row page — and taking the whole node reported a shape touch for each, which the epoch
        // then had to compare one by one. A retained chunk is not a shape.
        let slot = &mut arena.state_mut(node).scene.retained_chunk;
        if slot.is_none() {
            return;
        }
        let previous = slot.take();
        self.writes.push((node, previous));
    }

    /// Keeps the writes: the frame that made them is the one on screen.
    pub(crate) fn commit(&mut self) {
        self.writes.clear();
    }

    /// Puts every node back the way the frame found it, newest write first.
    pub(crate) fn revert(self, arena: &mut TreeArena) {
        for (node, previous) in self.writes.into_iter().rev() {
            arena.state_mut(node).scene.retained_chunk = previous;
        }
    }
}

/// The frame's own accumulators, bundled so the walk carries one mutable reference instead of three.
///
/// They belong together: each answers a question about *the frame being built* — how many commands it
/// emitted, how many chunks it replayed, and what retention it wrote — and a walk that had grown to
/// eight arguments for them was one that would have grown to nine.
#[derive(Default)]
pub(crate) struct FrameScratch {
    /// Drawing commands this frame emitted.
    pub(crate) new_commands: usize,
    /// Stacking contexts served from their retained chunk.
    pub(crate) cached_chunks: usize,
    /// The retention writes, for the commit or the revert.
    pub(crate) retention: RetentionLog,
}
