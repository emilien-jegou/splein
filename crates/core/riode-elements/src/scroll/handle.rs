// Responsibility: Scroll signal state, programmatic and smooth scroll handles, viewport publication, and configuration enums.
#![allow(clippy::too_many_arguments)] // The reveal helper takes the complete reveal configuration.

use super::motion::{ScrollMotion, LAMBDA_KEYS};
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::{Direction, ResolvedRect};
use riode_core::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use riode_core::reactive::{use_signal, Signal};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Scrollbar {
    #[default]
    Auto,
    Visible,
    Hidden,
}

/// Where a scroll view's viewport actually is, published once the view mounts.
///
/// A `ScrollHandle` outlives the question "is this target on screen": the view owns its viewport
/// ref and hands it here, so a client that only holds the handle can still measure. `axis` rides
/// along because the offset is a scalar and the caller must know which way it points.
#[derive(Clone)]
pub struct ScrollViewport {
    /// The clipping viewport, in window coordinates.
    pub viewport: ElementRef,
    /// Which axis [`ScrollHandle::offset`] moves along.
    pub axis: Direction,
}

/// The client's grip on one scroll axis.
///
/// The *state* is the shared [`ScrollMotion`], not these signals: the signals are published mirrors,
/// so a caller can read the offset and the speed without being able to desynchronise the physics.
/// Every mutator here speaks in intent — place, aim, brake — and the same motion object answers.
#[derive(Clone)]
pub struct ScrollHandle {
    pub offset: Signal<f32>,
    pub max: Signal<f32>,
    /// Current speed, logical px/s: what a fling or an autoscroll is doing right now.
    pub velocity: Signal<f32>,
    motion: Rc<RefCell<ScrollMotion>>,
    viewport: Rc<RefCell<Option<ScrollViewport>>>,
}

impl ScrollHandle {
    /// Scrolls immediately, cancelling any smooth scroll in flight.
    pub fn scroll_to(&self, offset: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_to").entered());
        let next = offset.clamp(0.0, self.max.get().max(0.0));
        self.motion.borrow_mut().place(next);
        self.offset.set(next);
    }

    pub fn scroll_by(&self, delta: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_by").entered());
        self.scroll_to(self.offset.get() + delta);
    }

    pub fn scroll_to_index(&self, index: usize, row_size: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_to_index").entered());
        self.scroll_to(index as f32 * row_size.max(1.0));
    }

    pub fn scroll_into_view(&self, rect_pos: f32, rect_size: f32, view_size: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_into_view").entered());
        let cur = self.offset.get();
        let next = if rect_pos < cur {
            rect_pos
        } else if rect_pos + rect_size > cur + view_size {
            rect_pos + rect_size - view_size
        } else {
            return;
        };
        self.scroll_to(next.clamp(0.0, self.max.get().max(0.0)));
    }

    /// Glides to an offset, retargeting if one is already in flight.
    ///
    /// The curve lives in the scroll view's own clamp rather than here: that is the only place that
    /// knows `dt`, the live `max`, and whether the user has grabbed the view since. Aiming keeps the
    /// current velocity, so a reveal that interrupts a fling does not restart from a standstill.
    pub fn animate_to(&self, offset: f32) {
        let target = offset.clamp(0.0, self.max.get().max(0.0));
        self.motion.borrow_mut().aim(target, LAMBDA_KEYS);
    }

    /// Whether a smooth scroll is still in flight.
    pub fn is_animating(&self) -> bool {
        self.motion.borrow().is_active()
    }

    /// Feeds a drag-autoscroll speed, or releases it.
    ///
    /// One call per frame per candidate scroller: a non-zero speed ramps the motion up at `λ_accel`,
    /// and `0` brakes it, so leaving the band decelerates over ~100 ms rather than stopping dead.
    pub fn crawl(&self, speed: f32) {
        let mut motion = self.motion.borrow_mut();
        if speed == 0.0 {
            motion.brake();
        } else {
            let cap = motion.gesture_cap();
            motion.crawl(speed.clamp(-cap, cap));
        }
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

    /// Brings `rect` (window coordinates) into the viewport, if it is outside it.
    ///
    /// `margin` insets the visible band so a target does not land flush against the edge; it is
    /// clamped to half the viewport so a small viewport cannot invert the band. Returns whether
    /// the offset was changed — a client retrying a nested chain uses that to know when to stop.
    ///
    /// `smooth: false` jumps instead, which is what a reduced-motion preference asks for.
    pub fn reveal(&self, rect: ResolvedRect, margin: f32, smooth: bool) -> bool {
        let Some(view) = self.viewport_rect() else {
            return false;
        };
        let axis = self.axis();
        let next = reveal_goal(rect, view, axis, self.offset.get(), self.max.get(), margin);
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

    /// The window rect of the viewport, once the view has published and laid out.
    pub fn viewport_rect(&self) -> Option<ResolvedRect> {
        self.viewport.borrow().as_ref()?.viewport.rect()
    }

    /// Which axis this handle scrolls along.
    pub fn axis(&self) -> Direction {
        self.viewport
            .borrow()
            .as_ref()
            .map(|view| view.axis)
            .unwrap_or(Direction::Vertical)
    }

    /// Publishes the viewport geometry. Called by the scroll view once it owns its refs.
    pub(crate) fn publish_viewport(&self, viewport: ElementRef, axis: Direction) {
        *self.viewport.borrow_mut() = Some(ScrollViewport { viewport, axis });
    }

    /// The motion this axis is steering. The view and its input handlers share it.
    pub(crate) fn motion(&self) -> Rc<RefCell<ScrollMotion>> {
        Rc::clone(&self.motion)
    }
}

/// Where the offset has to land to bring `rect` inside `viewport`, or `None` when it is already
/// inside the margin band, when the move would be sub-pixel, or when it is pinned at an edge.
///
/// Pure, so the arithmetic that decides where a reveal goes can be tested without a layout pass:
/// the band insets at both ends, the clamp against `max`, and the sub-pixel floor are all policy,
/// and every one of them has a way of being wrong that a scroll view would hide.
fn reveal_goal(
    rect: ResolvedRect,
    viewport: ResolvedRect,
    axis: Direction,
    offset: f32,
    max: f32,
    margin: f32,
) -> Option<f32> {
    let (pos, size, start, extent) = match axis {
        Direction::Vertical => (rect.y, rect.height, viewport.y, viewport.height),
        Direction::Horizontal => (rect.x, rect.width, viewport.x, viewport.width),
    };
    // Half the viewport is the point where the band would invert and the two ends would cross.
    let margin = margin.max(0.0).min(extent * 0.5);
    let lead = start + margin;
    let trail = start + extent - margin;
    let next = if pos < lead {
        offset - (lead - pos)
    } else if pos + size > trail {
        offset + (pos + size - trail)
    } else {
        return None;
    };
    let next = next.clamp(0.0, max.max(0.0));
    // Sub-pixel movement would restart a spring only to end where it already is.
    ((next - offset).abs() >= 0.5).then_some(next)
}

/// One handle per scroll axis, with its motion filed under this scope so a rebuild keeps it.
pub fn use_scroll(initial: f32) -> ScrollHandle {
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
    ScrollHandle {
        offset: use_signal(initial),
        max: use_signal(0.0),
        velocity: use_signal(0.0),
        motion,
        viewport: Rc::new(RefCell::new(None)),
    }
}

pub struct OnScroll(pub Rc<dyn Fn(f32)>);

impl<F: Fn(f32) + 'static> From<F> for OnScroll {
    fn from(f: F) -> Self {
        Self(Rc::new(f))
    }
}

#[derive(Clone)]
pub struct RowFn(pub Rc<dyn Fn(usize) -> Element>);

impl<F: Fn(usize) -> Element + 'static> From<F> for RowFn {
    fn from(f: F) -> Self {
        Self(Rc::new(f))
    }
}

#[cfg(test)]
#[path = "handle_tests.rs"]
mod handle_tests;
