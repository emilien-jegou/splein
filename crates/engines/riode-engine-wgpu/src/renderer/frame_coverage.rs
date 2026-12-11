// Responsibility: What a frame actually wrote, and the check that no pass read past it.

use super::imports::*;
use super::scene_build::{dependencies, Dependency};

/// The regions a frame wrote, in logical px, and the shortfall of every pass that read past them.
///
/// The point of this type is a distinction the renderer used to blur: an effect's source can be the
/// *frame target*, which is loaded and therefore holds last frame's pixels where this frame wrote
/// nothing, or an *intermediate*, which is cleared to transparent before it is painted and therefore
/// holds nothing at all outside the region painted this frame. Reading an unpainted texel is only
/// wrong for the second kind — which is exactly the case that broke every demo when the repaint unit
/// was narrowed, and exactly the case no pixel-equality probe can see, because the two arms disagree
/// only on frames nobody renders in a test.
///
/// So the numbers are kept apart on purpose:
///
/// - [`Self::intermediate_px`] is a **defect**: a layer's box was not fully painted this frame while
///   its source texture had been cleared, so its output is transparent where it wanted content. A
///   probe asserts zero.
/// - [`Self::frame_px`] is a **claim**: a pass read the frame target outside what this frame painted.
///   That is legal only because the region was unchanged since last frame, which is the damage
///   plan's assertion to make and no structural check can confirm it. Reported, never asserted —
///   and the check that follows a frame is what confirms it, unconditionally.
pub(crate) struct FrameCoverage {
    /// The frame target, in logical px. Footprints are clamped to it: a pass that samples past the
    /// target reads nothing, and a full redraw reads nothing there either, so the two agree and
    /// counting it would invent defects nobody can see.
    target: ResolvedRect,
    /// Regions written with content this frame. Disjoint by construction: `DamageRegion::push`
    /// merges anything that meets, and merging only ever over-covers, which keeps the check from
    /// inventing defects.
    painted: DamageRegion,
    /// Intermediate shortfall in logical px², summed over every dependency: cleared-away source
    /// texels a layer's own box needed this frame.
    pub(crate) intermediate_px: f32,
    /// Frame-target shortfall in logical px².
    pub(crate) frame_px: f32,
    /// The first dependency that read past an intermediate, for the trace line.
    pub(crate) first_defect: Option<ResolvedRect>,
}

impl FrameCoverage {
    pub(crate) fn new(target: ResolvedRect) -> Self {
        Self {
            target,
            painted: DamageRegion::new(),
            intermediate_px: 0.0,
            frame_px: 0.0,
            first_defect: None,
        }
    }

    /// Records that `rect` was written by a chunk this frame.
    pub(crate) fn record(&mut self, rect: ResolvedRect) {
        if !rect.is_empty() {
            self.painted.push(rect);
        }
    }

    /// Records what a chunk wrote: its scissor when it had one, its bounds when it did not.
    ///
    /// An unclipped chunk can write anywhere its draw boxes reach, and the compiled chunk bounds are
    /// those draw boxes — the same bound tile culling and chunk caching already rely on. Depending on
    /// it here is the weakest assumption in this file, and it is the one to revisit if a defect is
    /// ever reported that the chunk bounds do not contain.
    pub(crate) fn record_chunk(
        &mut self,
        chunk: &riode_core::scene::SceneChunk,
        clips: &[Option<ResolvedRect>],
    ) {
        if clips.iter().any(Option::is_none) {
            self.record(chunk.bounds);
            return;
        }
        for clip in clips.iter().flatten() {
            self.record(*clip);
        }
    }

    /// Area of `rect` outside what this frame painted, in logical px².
    ///
    /// Exact while `painted` holds disjoint rects, which `DamageRegion::push` guarantees; when it
    /// clusters down to its capacity the merged rects only grow, so this under-reports a shortfall
    /// rather than over-reporting one.
    pub(crate) fn uncovered(&self, rect: &ResolvedRect) -> f32 {
        let total = (rect.width * rect.height).max(0.0);
        let covered: f32 = self
            .painted
            .rects()
            .iter()
            .map(|painted| {
                let overlap = painted.intersect(rect);
                (overlap.width * overlap.height).max(0.0)
            })
            .sum();
        (total - covered).max(0.0)
    }

    /// Tallies what every dependency in `scene` read past what the frame wrote.
    ///
    /// Called once per frame after rasterization. Nothing here changes a pixel; the numbers go to the
    /// trace line and to the renderer's counters, where a probe can assert on them.
    pub(crate) fn audit(&mut self, scene: &Scene) {
        for chunk in scene.iter() {
            for dependency in dependencies(chunk) {
                self.audit_one(&dependency);
            }
        }
    }

    fn audit_one(&mut self, dependency: &Dependency) {
        // Which rect has to be painted depends on which texture the pass reads.
        //
        // An intermediate -- a layer's own content target, or a parent's when this layer is nested --
        // is cleared to transparent before it is painted, so anything the pass reads inside it has to
        // have been written. What it reads *outside* its layer's box is transparent in a full redraw
        // too, because nothing ever paints there: the layer's children live inside its box. So the
        // rect to check is the box, not the footprint. That distinction is the difference between an
        // assertion and a false alarm, and it is why `region` and `footprint` stay separate: the
        // footprint answers "which changes can reach me", the box answers "was my source written".
        //
        // The frame target is loaded instead, so an unpainted texel there holds last frame's value,
        // and whether that is still the right one is the damage plan's claim -- no structural check
        // can confirm it. Reported, never asserted.
        let intermediate = !dependency.backdrop || dependency.nested;
        let needed = if intermediate {
            dependency.region
        } else {
            dependency.footprint
        };
        let needed = needed.intersect(&self.target);
        if needed.is_empty() {
            return;
        }
        let shortfall = self.uncovered(&needed);
        if shortfall <= 0.5 {
            return;
        }
        if intermediate {
            self.intermediate_px += shortfall;
            if self.first_defect.is_none() {
                self.first_defect = Some(needed);
            }
        } else {
            self.frame_px += shortfall;
        }
    }
}
