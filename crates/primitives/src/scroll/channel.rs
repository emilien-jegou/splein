// Responsibility: One scroll axis channel — the motion steering it and the signals publishing it.

use super::motion::{ScrollMotion, LAMBDA_KEYS};
use riode_core::foundation::{Direction, ResolvedRect};
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value,
};
use riode_core::reactive::{use_signal, Signal};
use std::cell::RefCell;
use std::rc::Rc;

/// One axis of a viewport: where it is, how far it may go, and the physics moving it.
///
/// The split from a single `Direction` is the whole point: a trackpad steers both axes in one
/// gesture, and one scalar could only ever say one. Nothing here is new physics — `ScrollMotion` was
/// already "one axis of scroll motion" — so a two-axis viewport is two of these side by side, and a
/// one-axis viewport is one, unchanged.
#[derive(Clone)]
pub struct ScrollAxisChannel {
    /// The axis this channel moves along. It is also the flow its content takes.
    pub direction: Direction,
    /// The offset being shown, published from the motion.
    pub offset: Signal<f32>,
    /// `content - viewport`, never negative.
    pub max: Signal<f32>,
    /// Current speed, logical px/s.
    pub velocity: Signal<f32>,
    pub(crate) motion: Rc<RefCell<ScrollMotion>>,
}

#[bon::bon]
impl ScrollAxisChannel {
    /// Whether this channel moves horizontally.
    pub fn is_horizontal(&self) -> bool {
        self.direction == Direction::Horizontal
    }

    /// Scrolls immediately, cancelling any smooth scroll in flight.
    pub fn scroll_to(&self, offset: f32) {
        let next = offset.clamp(0.0, self.max.get().max(0.0));
        self.motion.borrow_mut().place(next);
        self.offset.set(next);
    }

    pub fn scroll_by(&self, delta: f32) {
        self.scroll_to(self.offset.get() + delta);
    }

    /// Glides to an offset, retargeting if one is already in flight.
    pub fn animate_to(&self, offset: f32) {
        let target = offset.clamp(0.0, self.max.get().max(0.0));
        self.motion.borrow_mut().aim(target, LAMBDA_KEYS);
    }

    /// Stops where it is: a smooth scroll is cancelled, a fling is braked.
    pub fn stop(&self) {
        let mut motion = self.motion.borrow_mut();
        if motion.v == 0.0 {
            let x = motion.x;
            motion.place(x);
        } else {
            motion.brake();
        }
    }

    /// Feeds a drag-autoscroll speed, or releases it.
    pub fn crawl(&self, speed: f32) {
        let mut motion = self.motion.borrow_mut();
        if speed == 0.0 {
            motion.brake();
        } else {
            let cap = motion.gesture_cap();
            motion.crawl(speed.clamp(-cap, cap));
        }
    }

    /// Whether a smooth scroll is still in flight.
    pub fn is_animating(&self) -> bool {
        self.motion.borrow().is_active()
    }

    /// Brings `rect` into `viewport` along this channel's axis, if it is outside the band.
    ///
    /// Returns whether the offset changed, so a client walking a chain of nested scrollers knows
    /// when to stop asking.
    #[builder]
    pub fn reveal_in(
        &self,
        rect: ResolvedRect,
        viewport: ResolvedRect,
        margin: f32,
        smooth: bool,
    ) -> bool {
        let next = super::handle::reveal_goal(
            rect,
            viewport,
            self.direction,
            self.offset.get(),
            self.max.get(),
            margin,
        );
        let Some(next) = next else {
            return false;
        };
        if smooth {
            self.animate_to(next);
        } else {
            self.scroll_to(next);
        }
        true
    }

    /// The motion this channel is steering. The view and its handlers share it.
    pub(crate) fn motion(&self) -> Rc<RefCell<ScrollMotion>> {
        Rc::clone(&self.motion)
    }
}

/// Allocates one channel, filing its motion under this scope so a rebuild keeps it.
///
/// The slot is taken whatever the axis set turns out to be: the view allocates both channels
/// unconditionally, because a hook order that depended on a prop would shift every slot after it the
/// first time an app changed `axis=`.
pub(crate) fn use_scroll_channel(direction: Direction, initial: f32) -> ScrollAxisChannel {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let motion = {
        let slot = next_slot(&scope);
        let existing = scope
            .is_stable()
            .then(|| recall_value::<Rc<RefCell<ScrollMotion>>>(&scope, slot))
            .flatten();
        existing.unwrap_or_else(|| {
            let fresh = Rc::new(RefCell::new(ScrollMotion::new(0.0)));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        })
    };
    ScrollAxisChannel {
        direction,
        offset: use_signal(initial),
        max: use_signal(0.0),
        velocity: use_signal(0.0),
        motion,
    }
}
