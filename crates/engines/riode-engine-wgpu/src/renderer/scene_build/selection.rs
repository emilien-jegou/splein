// Responsibility: The retained chunk-selection index — the renderer's holder of a `TileChunkIndex`
// that is patched per frame rather than rebuilt.

use super::super::imports::*;

/// The tile-to-chunk index, kept across frames and patched only where a chunk moved.
///
/// The index is a pure function of the chunks that survive viewport culling: their order and their
/// bounds. Rebuilding it is one insert per tile per chunk, which was the largest single term of an
/// idle frame's `scene_build` (measured 2026-12-14: ~100 µs of 133 µs on `workload_baseline` with the
/// hover idle, 25 chunks, debug profile) — so it became a value to retain. Retaining it whole was
/// only half the job: a scene with one moving chunk invalidated it every frame, which cost more than
/// the re-lowering it was meant to save (103.9 µs against 37.8 µs, same measurement, same day). The
/// index now patches the entries whose span changed and leaves the rest, so a mover costs its own
/// tiles and a still frame costs one comparison per chunk.
///
/// The holder keeps the bounds it hands over, so the per-frame call allocates nothing.
#[derive(Default)]
pub(crate) struct SelectionIndex {
    index: TileChunkIndex,
    bounds: Vec<(u32, ResolvedRect)>,
    ready: bool,
}

impl SelectionIndex {
    /// The index for this frame's chunks, patched against last frame's.
    pub(crate) fn resolve(&mut self, scene: &Scene, viewport: ResolvedRect) -> &TileChunkIndex {
        self.bounds.clear();
        self.bounds.extend(
            scene
                .iter()
                .enumerate()
                .filter(|(_, chunk)| chunk.bounds.overlaps(&viewport))
                .map(|(index, chunk)| (counts::fitted(index), chunk.bounds)),
        );
        if self.ready {
            self.index.update(&self.bounds, viewport);
        } else {
            self.index = TileChunkIndex::build(self.bounds.iter().copied(), viewport);
            self.ready = true;
        }
        &self.index
    }
}
