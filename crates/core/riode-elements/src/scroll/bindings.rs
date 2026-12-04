// Responsibility: The scroll viewport input handlers - drag, wheel, keys, track clicks, and the snap release (T4.5).

use super::clamp::ScrollGesture;
use super::motion::{Regime, ScrollMotion, LAMBDA_BRAKE, LAMBDA_KEYS, LAMBDA_WHEEL};
use super::snap::{settle_target, ScrollSnap, SnapGeometry};
use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::Direction;
use riode_core::input::KeyCode;
use riode_core::input::{ClickInfo, DragInfo, KeyEvent, Propagation, WheelInfo};
use riode_core::reactive::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How far ahead of the offset a wheel or a key may buffer its aim, as a fraction of the viewport.
///
/// A trackpad can deliver a burst of notches in one frame; without a bound, a flick queues a move
/// several seconds long and the view keeps travelling after the hand has stopped.
const AIM_SPAN: f32 = 1.5;

/// A page key moves this fraction of the viewport, so one line of the previous page stays visible.
const PAGE_FRACTION: f32 = 0.9;

pub(crate) struct ScrollBindings {
    pub(super) direction: Direction,
    pub(super) bounce: bool,
    pub(super) motion: Rc<RefCell<ScrollMotion>>,
    pub(super) gesture: Rc<ScrollGesture>,
    pub(super) offset: Signal<f32>,
    pub(super) hovered: Rc<Cell<bool>>,
    pub(super) key_view: ElementRef,
    pub(super) thumb_pos: Signal<f32>,
    pub(super) thumb_size: Signal<f32>,
    /// The content box — where the snap points are read from (T4.5).
    pub(super) content: ElementRef,
    pub(super) snap: ScrollSnap,
    pub(super) snap_offset: f32,
}

impl ScrollBindings {
    /// The banded offset for the motion's current `x`, published to the caller's signal.
    fn publish(&self, motion: &ScrollMotion) {
        let shown = if self.bounce {
            motion.shown()
        } else {
            motion.x.clamp(0.0, motion.max.max(0.0))
        };
        self.offset.set_if_changed(shown);
    }

    /// The viewport extent along this axis, for the caps that are a fraction of it.
    fn extent(&self) -> f32 {
        let rect = self.key_view.rect();
        match self.direction {
            Direction::Vertical => rect.map(|r| r.height).unwrap_or(600.0),
            Direction::Horizontal => rect.map(|r| r.width).unwrap_or(800.0),
        }
        .max(1.0)
    }

    pub(super) fn drag_start(&self, _info: &DragInfo) -> Propagation {
        let mut motion = self.motion.borrow_mut();
        self.gesture.start.set(motion.x);
        self.gesture.locked_out.set(false);
        // The finger owns the offset: no regime may move it until the release (§15.7).
        motion.held = true;
        let x = motion.x;
        motion.place(x);
        motion.held = true;
        Propagation::Stop
    }

    pub(super) fn drag_step(&self, info: &DragInfo) -> Propagation {
        if self.gesture.locked_out.get() {
            return Propagation::Stop;
        }
        let (main_delta, cross_delta) = match self.direction {
            Direction::Vertical => (info.delta.y, info.delta.x),
            Direction::Horizontal => (info.delta.x, info.delta.y),
        };
        if cross_delta.abs() > main_delta.abs() {
            self.gesture.locked_out.set(true);
            return Propagation::Stop;
        }
        let raw = self.gesture.start.get() - main_delta;
        let mut motion = self.motion.borrow_mut();
        motion.x = raw;
        motion.target = raw;
        self.publish(&motion);
        Propagation::Stop
    }

    pub(super) fn drag_end(&self, info: &DragInfo) -> Propagation {
        let locked_out = self.gesture.locked_out.get();
        self.gesture.locked_out.set(false);
        let velocity = match self.direction {
            Direction::Vertical => -info.velocity.y,
            Direction::Horizontal => -info.velocity.x,
        };
        let mut motion = self.motion.borrow_mut();
        motion.held = false;
        motion.v = velocity.clamp(-motion.gesture_cap(), motion.gesture_cap());
        if locked_out || motion.v == 0.0 {
            // A click, not a flick: land where the drag left the offset, no momentum (§15.6).
            let x = motion.x;
            motion.place(x);
            self.snap_release(&mut motion);
        } else if self.bounce && (motion.x < 0.0 || motion.x > motion.max) {
            motion.spring_back();
        } else {
            let v = motion.v;
            motion.fling(v);
            self.snap_release(&mut motion);
        }
        self.publish(&motion);
        Propagation::Stop
    }

    /// A release on a snapping viewport settles on the snap point nearest where the motion would
    /// land on its own (T4.5) — a fling's landing is its asymptote, a stopped drag lands where it
    /// stopped. Off it glides at the brake rate: a deliberate stop, inside the release budget.
    fn snap_release(&self, motion: &mut ScrollMotion) {
        if self.snap == ScrollSnap::None {
            return;
        }
        let Some(content_rect) = self.content.rect() else {
            return;
        };
        let content_lead = match self.direction {
            Direction::Vertical => content_rect.y,
            Direction::Horizontal => content_rect.x,
        };
        let rects = self.content.child_rects();
        let points = SnapGeometry {
            child_rects: &rects,
            content_lead,
            view_extent: self.extent(),
            max: motion.max,
            direction: self.direction,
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

    pub(super) fn wheel(&self, wheel: &WheelInfo) -> Propagation {
        let max = self.motion.borrow().max;
        if max <= 0.0 {
            // Nothing to scroll: the wheel belongs to whatever encloses this viewport.
            return Propagation::Bubble;
        }
        let delta = match self.direction {
            Direction::Vertical => wheel.delta_y,
            Direction::Horizontal => {
                if wheel.delta_x != 0.0 {
                    wheel.delta_x
                } else {
                    wheel.delta_y
                }
            }
        };
        if !delta.is_finite() || delta == 0.0 {
            return Propagation::Bubble;
        }
        let motion = self.motion.borrow();
        // Pinned at the end this delta pushes against: without a band to stretch there is no motion
        // to consume, so the wheel travels outward and the page behind keeps scrolling.
        let pinned = (delta > 0.0 && motion.x <= 0.0) || (delta < 0.0 && motion.x >= motion.max);
        drop(motion);
        if pinned && !self.bounce {
            return Propagation::Bubble;
        }
        let span = AIM_SPAN * self.extent();
        self.motion
            .borrow_mut()
            .nudge(-delta, LAMBDA_WHEEL, span);
        Propagation::Stop
    }

    pub(super) fn key(&self, key: &KeyEvent) -> Propagation {
        let max = self.motion.borrow().max;
        let page = PAGE_FRACTION * self.extent();
        let (dx, absolute) = match (self.direction, &key.code) {
            (Direction::Vertical, KeyCode::Up) => (-SCROLL_LINE, false),
            (Direction::Vertical, KeyCode::Down) => (SCROLL_LINE, false),
            (Direction::Horizontal, KeyCode::Left) => (-SCROLL_LINE, false),
            (Direction::Horizontal, KeyCode::Right) => (SCROLL_LINE, false),
            (_, KeyCode::PageUp) => (-page, false),
            (_, KeyCode::PageDown) => (page, false),
            (_, KeyCode::Char(' ')) => (if key.shift { -page } else { page }, false),
            (_, KeyCode::Home) => (0.0, true),
            (_, KeyCode::End) => (max, true),
            _ => return Propagation::Bubble,
        };
        if max <= 0.0 {
            return Propagation::Stop;
        }
        let mut motion = self.motion.borrow_mut();
        if absolute {
            motion.aim(dx, LAMBDA_KEYS);
        } else {
            let span = AIM_SPAN * self.extent();
            motion.nudge(dx, LAMBDA_KEYS, span);
        }
        Propagation::Stop
    }

    /// A click in the thumb track pages toward the pointer, which is the browser's behaviour and the
    /// only gesture the track has.
    pub(super) fn click(&self, info: &ClickInfo) {
        let max = self.motion.borrow().max;
        if max <= 0.0 {
            return;
        }
        let Some(v) = self.key_view.rect() else {
            return;
        };
        let (edge, size, pos) = match self.direction {
            Direction::Vertical => (
                info.position.x >= v.x + v.width - TRACK_ZONE,
                v.height,
                info.position.y - (v.y + self.thumb_pos.get()),
            ),
            Direction::Horizontal => (
                info.position.y >= v.y + v.height - TRACK_ZONE,
                v.width,
                info.position.x - (v.x + self.thumb_pos.get()),
            ),
        };
        if !edge {
            return;
        }
        let page = PAGE_FRACTION * size.max(1.0);
        let step = if pos < self.thumb_size.get() * 0.5 {
            -page
        } else {
            page
        };
        let span = AIM_SPAN * self.extent();
        self.motion.borrow_mut().nudge(step, LAMBDA_KEYS, span);
    }
}
