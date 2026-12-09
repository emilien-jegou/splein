// Responsibility: The scroll viewport input handlers — drag, wheel and keys steering both channels.

use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::motion::{Regime, ScrollMotion, LAMBDA_KEYS, LAMBDA_WHEEL};
use super::snap::ScrollSnap;
use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::input::KeyCode;
use riode_core::input::{ClickInfo, KeyEvent, Propagation, GesturePhase, WheelInfo};
use riode_core::reactive::Signal;
use std::cell::Cell;
use std::rc::Rc;

/// How far ahead of the offset a wheel or a key may buffer its aim, as a fraction of the viewport.
///
/// A trackpad can deliver a burst of notches in one frame; without a bound, a flick queues a move
/// several seconds long and the view keeps travelling after the hand has stopped.
const AIM_SPAN: f32 = 1.5;

/// A page key moves this fraction of the viewport, so one line of the previous page stays visible.
const PAGE_FRACTION: f32 = 0.9;

pub(crate) struct ScrollBindings {
    pub(super) axes: ScrollAxes,
    pub(super) x: ScrollAxisChannel,
    pub(super) y: ScrollAxisChannel,
    pub(super) bounce: bool,
    pub(super) gesture: Rc<ScrollGesture>,
    pub(super) hovered: Rc<Cell<bool>>,
    pub(super) key_view: ElementRef,
    /// The content box — where the snap points are read from (T4.5).
    pub(super) content: ElementRef,
    pub(super) snap: ScrollSnap,
    pub(super) snap_offset: f32,
    /// Track-click paging reads the leading channel's thumb, which the clamp publishes.
    pub(super) thumb_pos: Signal<f32>,
    pub(super) thumb_size: Signal<f32>,
    /// Whether the viewport builds a thumb track at all (`scrollbar != Hidden`).
    ///
    /// The pager needs it: with no track there is nothing to page toward, and the
    /// thumb metrics are never published, so every click in the band stepped forward.
    pub(super) track: bool,
}

impl ScrollBindings {
    /// The channel `offset()`, paging and snapping speak for: vertical when it moves.
    pub(super) fn lead(&self) -> &ScrollAxisChannel {
        if self.axes.y {
            &self.y
        } else {
            &self.x
        }
    }

    pub(super) fn enabled(&self) -> impl Iterator<Item = &ScrollAxisChannel> {
        self.axes
            .x
            .then_some(&self.x)
            .into_iter()
            .chain(self.axes.y.then_some(&self.y))
    }

    /// The viewport extent along one channel, or `None` before it is measured.
    ///
    /// No fabricated viewport: an unmeasured pane used to report 800×600, so a
    /// `PageDown` in the first frame moved 0.9 × 600 logical px whatever the real
    /// height was, and one felt notch of a session was capped to the wrong distance.
    pub(super) fn extent(&self, horizontal: bool) -> Option<f32> {
        let measured = self
            .key_view
            .rect()
            .map(|rect| if horizontal { rect.width } else { rect.height });
        measured.filter(|extent| *extent > 0.0)
    }

    /// How far ahead of the offset a wheel or a key may buffer its aim.
    ///
    /// Unmeasured means "no cap": the aim is bounded only to keep a burst from
    /// queueing seconds of travel, which is meaningless before the viewport has a
    /// size — and a fabricated one would silently truncate the first gesture.
    pub(super) fn aim_span(&self, horizontal: bool) -> f32 {
        match self.extent(horizontal) {
            Some(extent) => AIM_SPAN * extent,
            None => f32::INFINITY,
        }
    }

    /// The banded offset for this motion, published to the channel's signal.
    pub(super) fn publish(&self, channel: &ScrollAxisChannel, motion: &ScrollMotion) {
        let shown = if self.bounce {
            motion.shown()
        } else {
            motion.x.clamp(0.0, motion.max.max(0.0))
        };
        channel.offset.set_if_changed(shown);
    }

    /// One wheel event. Both deltas are used when both axes move, which is a trackpad's two-finger
    /// pan and is why a 2D viewport exists at all.
    ///
    /// The gesture's phase decides *whether* there is intent, not how much: an ended streak carries no
    /// delta, and treating its empty payload as a notch is what made a touchpad's last event either
    /// invisible (dropped by the bridge) or a nudge of zero.
    pub(super) fn wheel(&self, wheel: &WheelInfo) -> Propagation {
        if wheel.phase.is_end() {
            // The fingers lifted. A gesture that pulled this axis into its band is now a *release*,
            // and a release springs — that is the whole of the rubber band's return trip. Without
            // this the band is where the content stays, which is what a trackpad scrolled past the
            // top used to do. A gesture that ended inside the bounds has nothing to return, so it
            // still belongs to whatever encloses this viewport.
            let mut banded = false;
            for channel in self.enabled() {
                let mut motion = channel.motion.borrow_mut();
                let was = motion.regime;
                motion.spring_back();
                banded |= motion.regime != was;
                self.publish(channel, &motion);
            }
            return if banded {
                Propagation::Stop
            } else {
                Propagation::Bubble
            };
        }
        let mut moved = false;
        match (self.axes.x, self.axes.y) {
            (true, true) => {
                moved |= self.pull(&self.x, wheel.delta_x, wheel.phase);
                moved |= self.pull(&self.y, wheel.delta_y, wheel.phase);
            }
            (true, false) => {
                // A sideways strip answers a plain vertical wheel too: a wheel-only mouse cannot
                // express `delta_x`, and a strip that ignored it would never move for most users.
                let delta = if wheel.delta_x != 0.0 {
                    wheel.delta_x
                } else {
                    wheel.delta_y
                };
                moved |= self.pull(&self.x, delta, wheel.phase);
            }
            (false, true) => moved |= self.pull(&self.y, wheel.delta_y, wheel.phase),
            (false, false) => {}
        }
        if moved {
            Propagation::Stop
        } else {
            // Nothing to scroll, no delta, or pinned with no band to stretch: the wheel belongs to
            // whatever encloses this viewport.
            Propagation::Bubble
        }
    }

    /// One wheel or trackpad increment.
    ///
    /// It aims *past* the end when this axis bounces, because a pull that stops dead at the bound has
    /// no band to show and no release to spring from. Keys are the other case and say so themselves
    /// (`ScrollMotion::nudge`): a key press states a place, and a place is inside the bounds.
    pub(super) fn pull(
        &self,
        channel: &ScrollAxisChannel,
        delta: f32,
        phase: GesturePhase,
    ) -> bool {
        if !delta.is_finite() || delta == 0.0 {
            return false;
        }
        let motion = channel.motion.borrow();
        if motion.max <= 0.0 {
            return false;
        }
        let pinned = (delta > 0.0 && motion.x <= 0.0) || (delta < 0.0 && motion.x >= motion.max);
        drop(motion);
        if pinned && !self.bounce {
            return false;
        }
        let span = self.aim_span(channel.is_horizontal());
        let mut motion = channel.motion.borrow_mut();
        if phase == GesturePhase::Started && motion.regime == Regime::Smooth {
            // A fresh streak is a fresh intent: rebase the aim on the live offset, so a target left
            // over from the previous streak cannot swallow this gesture's first notch.
            motion.target = motion.x;
        }
        motion.pull(-delta, LAMBDA_WHEEL, span);
        true
    }

    /// One key press, in Chrome's map: an arrow scrolls *its* axis when that axis moves, and the
    /// page keys move the leading channel.
    pub(super) fn key(&self, key: &KeyEvent) -> Propagation {
        let lead = self.lead();
        // A page is a fraction of a viewport, so before one is measured there is
        // nothing to page: `None` makes the page keys bubble instead of travelling a
        // fabricated 0.9 × 600 px. Arrows do not depend on it and still work.
        let page = self
            .extent(lead.is_horizontal())
            .map(|extent| PAGE_FRACTION * extent);
        let page_up = page.map(|page| self.step(lead, -page)).unwrap_or(false);
        let page_down = page.map(|page| self.step(lead, page)).unwrap_or(false);
        let handled = match (&key.code, self.axes) {
            (KeyCode::Up, axes) if axes.y => self.step(&self.y, -SCROLL_LINE),
            (KeyCode::Down, axes) if axes.y => self.step(&self.y, SCROLL_LINE),
            (KeyCode::Left, axes) if axes.x => self.step(&self.x, -SCROLL_LINE),
            (KeyCode::Right, axes) if axes.x => self.step(&self.x, SCROLL_LINE),
            (KeyCode::PageUp, _) => page_up,
            (KeyCode::PageDown, _) => page_down,
            (KeyCode::Char(' '), _) => {
                if key.shift {
                    page_up
                } else {
                    page_down
                }
            }
            (KeyCode::Home, _) => self.aim(lead, 0.0),
            (KeyCode::End, _) => self.aim(lead, lead.motion.borrow().max),
            _ => false,
        };
        if handled {
            Propagation::Stop
        } else {
            Propagation::Bubble
        }
    }

    pub(super) fn step(&self, channel: &ScrollAxisChannel, delta: f32) -> bool {
        if channel.motion.borrow().max <= 0.0 {
            return false;
        }
        let span = self.aim_span(channel.is_horizontal());
        channel
            .motion
            .borrow_mut()
            .nudge(delta, LAMBDA_KEYS, span);
        true
    }

    pub(super) fn aim(&self, channel: &ScrollAxisChannel, target: f32) -> bool {
        if channel.motion.borrow().max <= 0.0 {
            return false;
        }
        channel.motion.borrow_mut().aim(target, LAMBDA_KEYS);
        true
    }

    /// A click in the thumb track pages toward the pointer, which is the browser's behaviour and the
    /// only gesture the track has.
    pub(super) fn click(&self, info: &ClickInfo) {
        // No track, no pager: with `scrollbar=Scrollbar::Hidden` there is no thumb
        // to aim at, and `thumb_size` stays 0 — which made every click in the
        // (invisible) track band page forward, right where an app puts its buttons.
        if !self.track {
            return;
        }
        let lead = self.lead();
        let motion = lead.motion.borrow();
        let max = motion.max;
        drop(motion);
        if max <= 0.0 {
            return;
        }
        let Some(v) = self.key_view.rect() else {
            return;
        };
        let (edge, size, pos) = if lead.is_horizontal() {
            (
                info.position.y >= v.y + v.height - TRACK_ZONE,
                v.width,
                info.position.x - (v.x + self.thumb_pos.get()),
            )
        } else {
            (
                info.position.x >= v.x + v.width - TRACK_ZONE,
                v.height,
                info.position.y - (v.y + self.thumb_pos.get()),
            )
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
        let span = self.aim_span(lead.is_horizontal());
        lead.motion.borrow_mut().nudge(step, LAMBDA_KEYS, span);
    }
}

#[cfg(test)]
#[path = "bindings_tests.rs"]
mod bindings_tests;
