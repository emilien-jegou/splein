// Single responsibility: Intersecting scissor-rect clip stack.

use riode_core::foundation::{Clip, ClipAxes, ResolvedRect};

/// Intersecting square-clip stack. Rounded clips are approximated by their
/// bounding box here; true rounded masking lands with the SDF pipeline.
///
/// Entries carry their axes: `clip_x` alone narrows the scissor horizontally and leaves the
/// vertical extent to whatever is outside it, which is what lets a drop shadow escape a
/// horizontally-scrolling strip.
#[derive(Default)]
pub(crate) struct ClipStack {
    stack: Vec<(ResolvedRect, ClipAxes)>,
}

impl ClipStack {
    pub(crate) fn reset(&mut self) {
        self.stack.clear();
    }

    pub(crate) fn push(&mut self, rect: &ResolvedRect, axes: ClipAxes) {
        self.stack.push((*rect, axes));
    }

    pub(crate) fn pop(&mut self) {
        self.stack.pop();
    }

    /// The folded region: every entry narrowed on its own axes, from an unbounded start.
    pub(crate) fn region(&self) -> Option<Clip> {
        let mut folded: Option<Clip> = None;
        for (rect, axes) in &self.stack {
            folded = Some(match folded {
                Some(outer) => axes.narrow(outer, rect),
                None => axes.bound(rect),
            });
        }
        folded
    }

    /// The folded region as a rect, for the scissor math downstream.
    ///
    /// The infinite extent is the renderer's stand-in for "this axis is not clipped", and it is
    /// produced in one place instead of by every fold: `Clip::to_unbounded_rect`, which
    /// `roadmap/audit-defensive.md` keeps for exactly this consumer.
    pub(crate) fn current(&self) -> Option<ResolvedRect> {
        self.region().map(Clip::to_unbounded_rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::builder().x(x).y(y).width(w).height(h).build()
    }

    #[test]
    fn a_one_axis_clip_leaves_the_other_axis_unbounded() {
        let mut stack = ClipStack::default();
        stack.push(&rect(10.0, 20.0, 100.0, 40.0), ClipAxes::X);
        let current = stack.current().expect("one clip is current");
        assert_eq!(current.x, 10.0, "the cut axis is the box's");
        assert_eq!(current.width, 100.0);
        assert!(
            current.y.is_infinite() && current.height.is_infinite(),
            "a shadow above the strip must not be scissored away: {current:?}"
        );
    }

    #[test]
    fn a_later_full_clip_defines_the_axis_the_first_left_open() {
        let mut stack = ClipStack::default();
        stack.push(&rect(0.0, 0.0, 200.0, 40.0), ClipAxes::X);
        stack.push(&rect(0.0, 0.0, 400.0, 400.0), ClipAxes::BOTH);
        let current = stack.current().expect("two clips fold");
        assert_eq!(
            current.width, 200.0,
            "the first clip owns the horizontal extent"
        );
        assert_eq!(
            current.height, 400.0,
            "nothing cut the vertical axis before the second clip, so its own extent is the cut"
        );
    }

    #[test]
    fn popping_restores_the_previous_extent() {
        let mut stack = ClipStack::default();
        stack.push(&rect(0.0, 0.0, 200.0, 40.0), ClipAxes::BOTH);
        stack.push(&rect(50.0, 0.0, 10.0, 10.0), ClipAxes::BOTH);
        assert_eq!(stack.current().map(|r| r.width), Some(10.0));
        stack.pop();
        assert_eq!(stack.current().map(|r| r.width), Some(200.0));
    }
}
