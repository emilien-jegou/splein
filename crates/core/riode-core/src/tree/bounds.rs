// Responsibility: A node's bounds in screen space — the box, what its paint reaches past it, and
// the two projections the engine's culling, damage and hit testing read.

use super::imports::*;
use super::*;

impl LayoutNode {
    pub const AA_PAD: f32 = 1.0;

    pub fn compute_visual_bounds(&self, tx: &Transform, active_clip: Option<Clip>) -> ResolvedRect {
        let (w, h) = (self.resolved_rect.width, self.resolved_rect.height);
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(w, 0.0),
            Point::new(0.0, h),
            Point::new(w, h),
        ];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let bounds = ResolvedRect::new(
            min_x - Self::AA_PAD,
            min_y - Self::AA_PAD,
            (max_x - min_x) + 2.0 * Self::AA_PAD,
            (max_y - min_y) + 2.0 * Self::AA_PAD,
        );
        active_clip.map_or(bounds, |clip| clip.restrict(&bounds))
    }

    /// How far past its box this node's own paint reaches: the paint bundle's stages, or the leaf's
    /// own ink when that is wider (a shadowed glyph run, a stroke).
    #[inline]
    fn ink_reach(&self) -> f32 {
        let ink = self
            .kind
            .primitive()
            .map_or(0.0, |primitive| primitive.ink_reach(&self.style, &self.state));
        self.style.paint.outsets(&self.geo()).largest().max(ink)
    }

    /// Painted bounds: the node box grown by every outward-painting stage
    /// (`Stroke::outsets`, `Shadow::outsets`, …) and by the leaf's own ink, then transformed. Hit
    /// testing intentionally continues to use `compute_visual_bounds`.
    pub fn compute_paint_bounds(
        &self,
        tx: &Transform,
        active_clip: Option<ResolvedRect>,
    ) -> ResolvedRect {
        let geo = self.geo();
        let boxed = ResolvedRect::new(0.0, 0.0, geo.width(), geo.height());
        let reached = self
            .style
            .paint
            .outsets(&geo)
            .max(Outsets::all(self.ink_reach()))
            .grow(&boxed);
        let corners = [
            Point::new(reached.x, reached.y),
            Point::new(reached.right(), reached.y),
            Point::new(reached.x, reached.bottom()),
            Point::new(reached.right(), reached.bottom()),
        ];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let bounds = ResolvedRect::new(
            min_x - Self::AA_PAD,
            min_y - Self::AA_PAD,
            max_x - min_x + 2.0 * Self::AA_PAD,
            max_y - min_y + 2.0 * Self::AA_PAD,
        );
        active_clip.map_or(bounds, |clip| bounds.intersect(&clip))
    }

    fn project_aa(tx: &Transform, rect: ResolvedRect, pad: f32) -> ResolvedRect {
        let corners = [
            Point::new(rect.x, rect.y),
            Point::new(rect.x + rect.width, rect.y),
            Point::new(rect.x, rect.y + rect.height),
            Point::new(rect.x + rect.width, rect.y + rect.height),
        ];
        let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
        let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        ResolvedRect::new(
            min_x - pad,
            min_y - pad,
            (max_x - min_x) + 2.0 * pad,
            (max_y - min_y) + 2.0 * pad,
        )
    }

    pub fn compute_layout_bounds(&self, tx: &Transform) -> ResolvedRect {
        let (w, h) = (self.resolved_rect.width, self.resolved_rect.height);
        Self::project_aa(tx, ResolvedRect::new(0.0, 0.0, w, h), 0.0)
    }
}
