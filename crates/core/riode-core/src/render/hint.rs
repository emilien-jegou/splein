// Responsibility: The repaint hint a backend is handed — what to redraw, and which pixels may move.
//
// This lived in `foundation/geometry.rs`, which is the vocabulary crate: it knows what a rect is,
// not what a frame should repaint. The repaint unit is a backend policy (`roadmap/architecture.md`),
// and it belongs beside the seam that consumes it. `pipeline::damage` decides *what* is dirty and
// answers with one of these; a backend reads it and never the reverse.

use smallvec::SmallVec;

use super::super::foundation::{Point, ResolvedRect};

/// A retained-pixel move a backend may apply before repainting damage.
///
/// Produced when scroll content translates inside its viewport: instead of
/// re-rasterizing the whole viewport, a capable backend memmoves the covered
/// region by `delta` (rounded to device px) and repaints only the damage —
/// which the damage plan keeps to the newly-exposed strip. Backends that do
/// not implement the blit expand each `clip` into damage (see
/// [`DamageRegion::expanded_without_blit`]) and repaint it from the new
/// scene: slower, but correct with no capability negotiation.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ScrollShift {
    /// The viewport box whose retained pixels moved, in screen space.
    pub clip: ResolvedRect,
    /// Content translation this frame (`new_origin − old_origin`), logical px.
    pub delta: Point,
}

/// Disjoint physical damage region capped at 4 non-overlapping rectangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageRegion {
    rects: SmallVec<[ResolvedRect; 4]>,
    /// Retained-pixel moves recorded this frame (see [`ScrollShift`]).
    ///
    /// Deliberately NOT merged by accumulation: frame history unions rects
    /// only, so a shift never leaks into another frame's region (a stale
    /// shift would move pixels the aged damage also covers). Backends read
    /// shifts from the current frame's region only.
    scroll_shifts: Vec<ScrollShift>,
}

impl DamageRegion {
    pub const MAX_RECTS: usize = 4;

    #[inline(always)]
    pub fn new() -> Self {
        Self {
            rects: SmallVec::new(),
            scroll_shifts: Vec::new(),
        }
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    #[inline(always)]
    pub fn rects(&self) -> &[ResolvedRect] {
        &self.rects
    }

    #[inline(always)]
    pub fn clear(&mut self) {
        self.rects.clear();
        self.scroll_shifts.clear();
    }

    /// Scroll shifts recorded this frame, in visit order (parents before children).
    #[inline(always)]
    pub fn scroll_shifts(&self) -> &[ScrollShift] {
        &self.scroll_shifts
    }

    /// Records a retained-pixel move. The damage plan pushes the exposed
    /// strip separately; shifts never stand in for damage.
    pub fn push_scroll_shift(&mut self, clip: ResolvedRect, delta: Point) {
        if clip.is_empty() || (delta.x == 0.0 && delta.y == 0.0) {
            return;
        }
        self.scroll_shifts.push(ScrollShift { clip, delta });
    }

    /// Fallback for backends without a scroll blit: the shift clips pushed as
    /// ordinary damage, shifts cleared. Rasterizing the result from the new
    /// scene is always correct — it just repaints the viewport instead of
    /// moving pixels.
    pub fn expanded_without_blit(&self) -> Self {
        let mut out = Self {
            rects: self.rects.clone(),
            scroll_shifts: Vec::new(),
        };
        for shift in &self.scroll_shifts {
            out.push(shift.clip);
        }
        out
    }

    /// Pushes a damaged rectangle, merging overlapping areas and applying greedy clustering if capacity is exceeded.
    pub fn push(&mut self, mut rect: ResolvedRect) {
        if rect.is_empty() {
            return;
        }

        // 1. Absorb all intersecting or touching rects into `rect`
        let mut i = 0;
        while i < self.rects.len() {
            if self.rects[i].intersects(&rect) {
                rect = self.rects[i].union(&rect);
                self.rects.swap_remove(i);
            } else {
                i += 1;
            }
        }

        self.rects.push(rect);

        // 2. If exceeding capacity, merge the single pair with the least added dead area
        if self.rects.len() > Self::MAX_RECTS {
            let mut best_pair = (0, 1);
            let mut min_added_area = f32::INFINITY;

            for a in 0..self.rects.len() {
                for b in (a + 1)..self.rects.len() {
                    let u = self.rects[a].union(&self.rects[b]);
                    let added_area = u.area() - self.rects[a].area() - self.rects[b].area();
                    if added_area < min_added_area {
                        min_added_area = added_area;
                        best_pair = (a, b);
                    }
                }
            }

            let (a, b) = best_pair;
            self.rects[a] = self.rects[a].union(&self.rects[b]);
            self.rects.swap_remove(b);
        }
    }

    /// Minimal bounding box enclosing all damage rectangles.
    #[inline]
    pub fn bounding_box(&self) -> ResolvedRect {
        self.rects
            .iter()
            .fold(ResolvedRect::ZERO, |acc, r| acc.union(r))
    }
}
