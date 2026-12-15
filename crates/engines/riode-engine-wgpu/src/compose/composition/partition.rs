// Responsibility: The fusion partition — which runs of a phase's passes share one draw, and the
// pass list each run indexes into.

use super::{Fusion, GroupPhase};
use riode_core::foundation::{LayerPaint, Pass, ShapeContainer};

/// The fusion partition of a phase: half-open ranges into [`passes_of`].
///
/// One group until a pass needs what the open draw cannot give it. `Space` is compared against
/// the group's *first* pass, because the wrapper belongs to the group: two passes in different
/// spaces cannot share one body.
pub(super) fn group_bounds(
    paint: &LayerPaint,
    phase: GroupPhase,
    fusion: Fusion,
) -> Vec<std::ops::Range<usize>> {
    let all = passes_of(paint, phase);
    if fusion == Fusion::OnePerPass {
        // Reference mode: every pass materialises, so a probe can compare this frame against the
        // fused one and prove the partition changed nothing.
        return (0..all.len()).map(|index| index..index + 1).collect();
    }
    if all.is_empty() {
        // A phase with no passes is still one (empty) group: the runner iterates
        // `0..group_count` and a zero count would mean a draw that never happens.
        return std::iter::once(0..0).collect();
    }
    let mut bounds = Vec::new();
    let mut start = 0usize;
    for index in 1..all.len() {
        let needs = all[index].needs();
        let space_changed = all[index].space() != all[start].space();
        // The composite phase binds the layer's content for every group, so a content read
        // never forces a boundary there; in the other phases the content texture only exists
        // outside the group being drawn.
        let content_splits = needs.content && phase != GroupPhase::Composite;
        if needs.isolate || content_splits || space_changed {
            bounds.push(start..index);
            start = index;
        }
    }
    if start < all.len() {
        bounds.push(start..all.len());
    }
    bounds
}

/// The passes of one phase, in paint order. Shape passes come first: their `resolve_geo`
/// output is the geometry every later pass reads.
pub(super) fn passes_of<'a>(paint: &'a LayerPaint, phase: GroupPhase) -> Vec<&'a dyn Pass> {
    let shape = |shape: &'a ShapeContainer| {
        shape
            .passes()
            .iter()
            .map(|pass| &**pass as &'a dyn Pass)
            .collect::<Vec<_>>()
    };
    match phase {
        GroupPhase::Surface => {
            let mut passes = paint.shape.as_ref().map_or_else(Vec::new, shape);
            if let Some(chain) = paint.surface.as_ref() {
                passes.extend(chain.passes().iter().map(|pass| &**pass as &dyn Pass));
            }
            passes
        }
        GroupPhase::Overlay => {
            let mut passes = paint.shape.as_ref().map_or_else(Vec::new, shape);
            if let Some(chain) = paint.after_children.as_ref() {
                passes.extend(chain.passes().iter().map(|pass| &**pass as &dyn Pass));
            }
            passes
        }
        GroupPhase::Composite => paint.composite.as_ref().map_or_else(Vec::new, |chain| {
            chain
                .passes()
                .iter()
                .map(|pass| &**pass as &dyn Pass)
                .collect()
        }),
    }
}
