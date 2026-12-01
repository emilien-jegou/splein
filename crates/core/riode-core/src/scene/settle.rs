// Single responsibility: Per-node desired/displayed rect placement.
//
// Settles subpixel placement (x/y); size remains the current layout's size.
//
// A node distinguishes two rects:
//
// A node distinguishes two rects:
// - *desired*: where layout put the box this frame (the engine's answer),
// - *displayed*: where the box actually paints (the renderer's answer).
//
// A node distinguishes two states while settling:
// - First sight: displayed snaps to round(desired) — crisp debut, no subpixel first paint.
// - Desired differs from last frame: moving — displayed follows exactly (smooth subpixel motion).
// - Desired bit-identical: truly still — displayed glides toward round(desired) at 1px/frame,
//   latches on arrival.
//
// The latch only engages on still frames, so oscillation never flicks it.

use crate::foundation::ResolvedRect;

const GLIDE_PER_FRAME: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct RectSettle {
    pub desired: ResolvedRect,
    pub displayed: ResolvedRect,
    pub latched: Option<ResolvedRect>,
    pub live: bool,
}

impl Default for RectSettle {
    fn default() -> Self {
        Self {
            desired: ResolvedRect::ZERO,
            displayed: ResolvedRect::ZERO,
            latched: None,
            live: false,
        }
    }
}

fn snap_rect(r: ResolvedRect) -> ResolvedRect {
    ResolvedRect::new(r.x.round(), r.y.round(), r.width.round(), r.height.round())
}

impl RectSettle {
    /// Observes one frame's desired rect, returning the settled paint rect.
    pub fn observe(&mut self, desired: ResolvedRect) -> ResolvedRect {
        if !desired.is_finite() {
            return self.displayed;
        }
        if !self.live {
        let snapped = snap_rect(desired);
            self.desired = desired;
            self.displayed = snapped;
            self.latched = Some(snapped);
            self.live = true;
            return snapped;
        }
        let position_changed = desired.x != self.desired.x || desired.y != self.desired.y;
        if position_changed {
            self.desired = desired;
            self.displayed = desired;
            self.latched = None;
            return desired;
        }
        self.desired = desired;
        self.displayed.width = desired.width;
        self.displayed.height = desired.height;
        let target = snap_rect(desired);
        let d = ResolvedRect::new(
            target.x - self.displayed.x,
            target.y - self.displayed.y,
            0.0,
            0.0,
        );
        if d.x == 0.0 && d.y == 0.0 {
            self.latched = Some(target);
        } else {
            let move_towards = |val: f32, delta: f32| -> f32 {
                if delta.abs() <= GLIDE_PER_FRAME {
                    val + delta
                } else {
                    val + delta.clamp(-GLIDE_PER_FRAME, GLIDE_PER_FRAME)
                }
            };
            self.displayed = ResolvedRect::new(
                move_towards(self.displayed.x, d.x),
                move_towards(self.displayed.y, d.y),
                desired.width,
                desired.height,
            );
            let remaining = ResolvedRect::new(
                target.x - self.displayed.x,
                target.y - self.displayed.y,
                0.0,
                0.0,
            );
            if remaining.x == 0.0 && remaining.y == 0.0 {
                self.latched = Some(target);
            } else {
                self.latched = None;
            }
        }
        self.displayed
    }

    pub fn is_settled(&self) -> bool {
        self.live
            && self
                .latched
                .is_some_and(|l| l.x == self.displayed.x && l.y == self.displayed.y)
    }

    pub fn needs_settle(&self) -> bool {
        self.live && !self.is_settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_changes_do_not_keep_position_settling_active() {
        let mut settle = RectSettle::default();
        settle.observe(ResolvedRect::new(1.2, 2.4, 20.0, 10.0));
        assert!(settle.is_settled());

        let displayed = settle.observe(ResolvedRect::new(1.2, 2.4, 30.0, 15.0));

        assert_eq!(displayed.width, 30.0);
        assert_eq!(displayed.height, 15.0);
        assert!(settle.is_settled());
        assert!(!settle.needs_settle());
    }
}
