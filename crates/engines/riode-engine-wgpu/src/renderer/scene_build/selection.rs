// Responsibility: The retained chunk-selection index — rebuilt when the chunk set changes, reused
// when it does not.

use std::hash::{Hash, Hasher};

use super::super::imports::*;

/// The tile-to-chunk index, kept across frames and rebuilt only when its input changes.
///
/// The index is a pure function of the chunks that survive viewport culling: their order, their
/// bounds, and the scale and viewport they were resolved against. Rebuilding it is one hash insert
/// per tile per chunk, which is the largest single term of an idle frame's `scene_build` (measured
/// 2026-12-14: ~100 us of 133 us on `workload_baseline` with the hover idle, 25 chunks, debug
/// profile). None of that input changes on a frame where nothing moved, so the index is a value to
/// retain, not a thing to recompute — the same argument the chunk cache itself rests on.
///
/// The signature is the *ordered* list of the surviving bounds. A reordered chunk list with the same
/// multiset of rects is a different index, because the index stores chunk *positions*: reusing one
/// across a reorder would hand back a position whose bounds are somebody else's. Hashing the ordered
/// list costs one pass with no allocation, which is what makes retention cheaper than the rebuild it
/// replaces.
#[derive(Default)]
pub(crate) struct SelectionIndex {
    signature: Option<u64>,
    index: TileChunkIndex,
}

impl SelectionIndex {
    /// The index for this frame's chunks, rebuilt only if the chunk set changed since last call.
    pub(crate) fn resolve(
        &mut self,
        scene: &Scene,
        viewport: ResolvedRect,
        scale: f32,
    ) -> &TileChunkIndex {
        let signature = signature_of(surviving(scene, viewport), viewport, scale);
        if self.signature != Some(signature) {
            self.index = TileChunkIndex::build(
                scene
                    .iter()
                    .enumerate()
                    .filter(|(_, chunk)| chunk.bounds.overlaps(&viewport))
                    .map(|(index, chunk)| (counts::fitted(index), chunk.bounds)),
                viewport,
            );
            self.signature = Some(signature);
        }
        &self.index
    }
}

/// The bounds of the chunks the index is built from, in chunk order.
fn surviving(scene: &Scene, viewport: ResolvedRect) -> impl Iterator<Item = ResolvedRect> + '_ {
    scene
        .iter()
        .filter(move |chunk| chunk.bounds.overlaps(&viewport))
        .map(|chunk| chunk.bounds)
}

/// What the index is a function of: the ordered bounds of the surviving chunks, the viewport they
/// were culled against, and the scale in one of them.
fn signature_of(
    bounds: impl Iterator<Item = ResolvedRect>,
    viewport: ResolvedRect,
    scale: f32,
) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    hash_rect(&mut hasher, viewport);
    scale.to_bits().hash(&mut hasher);
    let mut survivors = 0usize;
    for rect in bounds {
        survivors += 1;
        hash_rect(&mut hasher, rect);
    }
    survivors.hash(&mut hasher);
    hasher.finish()
}

fn hash_rect(hasher: &mut rustc_hash::FxHasher, rect: ResolvedRect) {
    for bits in [rect.x, rect.y, rect.width, rect.height] {
        bits.to_bits().hash(hasher);
    }
}

#[cfg(test)]
mod tests {
    use super::signature_of;
    use riode::foundation::ResolvedRect;

    fn rect(x: f32, y: f32) -> ResolvedRect {
        ResolvedRect::new(x, y, 100.0, 100.0)
    }

    fn viewport() -> ResolvedRect {
        ResolvedRect::new(0.0, 0.0, 800.0, 600.0)
    }

    fn signature(bounds: &[ResolvedRect]) -> u64 {
        signature_of(bounds.iter().copied(), viewport(), 1.0)
    }

    /// The same chunk set is the same index: that equality is the whole reason the index is kept.
    #[test]
    fn an_unchanged_chunk_set_keeps_its_signature() {
        assert_eq!(
            signature(&[rect(0.0, 0.0), rect(120.0, 40.0)]),
            signature(&[rect(0.0, 0.0), rect(120.0, 40.0)])
        );
    }

    /// A chunk that moved is a different index: it is bucketed in different tiles.
    #[test]
    fn a_moved_chunk_is_a_different_signature() {
        assert_ne!(
            signature(&[rect(0.0, 0.0), rect(120.0, 40.0)]),
            signature(&[rect(0.0, 0.0), rect(124.0, 40.0)])
        );
    }

    /// The index stores chunk *positions*, so a reorder with identical rects is not the same index:
    /// reusing one would hand back a position whose bounds belong to another chunk.
    #[test]
    fn a_reordered_chunk_list_is_a_different_signature() {
        let first = rect(0.0, 0.0);
        let second = rect(120.0, 40.0);
        assert_ne!(signature(&[first, second]), signature(&[second, first]));
    }

    /// A resize or a zoom re-culls and re-buckets everything, even with the chunks' content intact.
    #[test]
    fn a_new_viewport_or_scale_is_a_different_signature() {
        let bounds = [rect(0.0, 0.0)];
        let base = signature_of(bounds.iter().copied(), viewport(), 1.0);
        assert_ne!(
            base,
            signature_of(
                bounds.iter().copied(),
                ResolvedRect::new(0.0, 0.0, 1000.0, 600.0),
                1.0
            )
        );
        assert_ne!(base, signature_of(bounds.iter().copied(), viewport(), 2.0));
    }

    /// A chunk leaving the scene is a different index, even if every surviving rect is unchanged:
    /// the surviving positions shift, and the index is positions.
    #[test]
    fn losing_a_chunk_is_a_different_signature() {
        assert_ne!(
            signature(&[rect(0.0, 0.0), rect(120.0, 40.0)]),
            signature(&[rect(0.0, 0.0)])
        );
    }
}
