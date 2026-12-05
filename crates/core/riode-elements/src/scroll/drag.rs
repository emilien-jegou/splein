// Responsibility: The drag gesture over both channels, and the snap release that ends it.

use super::bindings::ScrollBindings;
use super::motion::{Regime, LAMBDA_BRAKE};
use super::snap::{settle_target, ScrollSnap, SnapGeometry};
use super::*;
use riode_core::input::{DragInfo, Propagation};

impl ScrollBindings {
    /// Owns both channels for the length of a drag: the finger decides, no regime may move them.
    pub(super) fn drag_start(&self, _info: &DragInfo) -> Propagation {
        for channel in self.enabled() {
            let mut motion = channel.motion.borrow_mut();
            self.gesture.start(channel.is_horizontal()).set(motion.x);
            motion.held = true;
            let x = motion.x;
            motion.place(x);
            motion.held = true;
        }
        Propagation::Stop
    }

    /// A two-axis viewport pans both ways at once, which is what a trackpad does; a one-axis
    /// viewport takes the projection of the gesture onto its own axis.
    ///
    /// There is deliberately no cross-axis veto: the old code abandoned the whole gesture the moment
    /// the other axis won a sample, so a diagonal drag on a page stopped scrolling entirely instead of
    /// scrolling by `delta.y`. A diagonal drag on a page is a vertical gesture with some slip in it.
    pub(super) fn drag_step(&self, info: &DragInfo) -> Propagation {
        for channel in self.enabled() {
            let delta = if channel.is_horizontal() {
                info.delta.x
            } else {
                info.delta.y
            };
            let raw = self.gesture.start(channel.is_horizontal()).get() - delta;
            let mut motion = channel.motion.borrow_mut();
            motion.x = raw;
            motion.target = raw;
            self.publish(channel, &motion);
        }
        Propagation::Stop
    }

    pub(super) fn drag_end(&self, info: &DragInfo) -> Propagation {
        for channel in self.enabled() {
            let velocity = if channel.is_horizontal() {
                -info.velocity.x
            } else {
                -info.velocity.y
            };
            let mut motion = channel.motion.borrow_mut();
            motion.held = false;
            motion.v = velocity.clamp(-motion.gesture_cap(), motion.gesture_cap());
            if motion.v == 0.0 {
                // A click, not a flick: land where the drag left the offset, no momentum (§15.6).
                let x = motion.x;
                motion.place(x);
            } else if self.bounce && (motion.x < 0.0 || motion.x > motion.max) {
                motion.spring_back();
            } else {
                let v = motion.v;
                motion.fling(v);
            }
        }
        // One release, one settle per moving axis: a two-axis viewport snaps both channels, since a
        // sideways carousel and a vertical page can each have snap points.
        for channel in self.enabled() {
            self.snap_release(channel);
        }
        Propagation::Stop
    }

    /// A release on a snapping viewport settles on the snap point nearest where the motion would
    /// land on its own (T4.5) — a fling's landing is its asymptote, a stopped drag lands where it
    /// stopped. Off it glides at the brake rate: a deliberate stop, inside the release budget.
    ///
    /// Snap geometry is one axis of child positions, so each channel reads its own axis of the same
    /// child rects: `snap` on a two-axis viewport settles both channels, not just the page.
    fn snap_release(&self, channel: &ScrollAxisChannel) {
        if self.snap == ScrollSnap::None {
            return;
        }
        let Some(content_rect) = self.content.rect() else {
            return;
        };
        let horizontal = channel.is_horizontal();
        let content_lead = if horizontal {
            content_rect.x
        } else {
            content_rect.y
        };
        let rects = self.content.child_rects();
        let mut motion = channel.motion.borrow_mut();
        let points = SnapGeometry {
            child_rects: &rects,
            content_lead,
            view_extent: self.extent(horizontal).unwrap_or(0.0),
            max: motion.max,
            direction: channel.direction,
            snap_offset: self.snap_offset,
        }
        .offsets(self.snap);
        // A fling lands on its closed-form asymptote; a stopped drag lands where it
        // stopped, so a stale velocity must not leak into the landing.
        let regime = motion.regime;
        let v = if regime == Regime::Drive { motion.v } else { 0.0 };
        let lambda = if regime == Regime::Drive { motion.lambda } else { 1.0 };
        if let Some(point) = settle_target(regime, motion.x, v, lambda, &points) {
            motion.aim(point, LAMBDA_BRAKE);
        }
    }
}
