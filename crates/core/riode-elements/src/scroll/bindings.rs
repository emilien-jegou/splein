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
    /// Whether this viewport answers the keyboard (`keys`, default true).
    ///
    /// A viewport registers `on:key` unconditionally, so "declining the keyboard" is the handler
    /// bubbling instead of stopping: the walk continues to whatever encloses this box, which is the
    /// outer scroll area or the app's own shortcut layer.
    pub(super) keys: bool,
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
            // The fingers lifted: a band springs home, or a coast begins (`release::end`).
            return release::end(self, wheel);
        }
        let mut moved = false;
        match (self.axes.x, self.axes.y) {
            (true, true) => {
                moved |= self.pull(&self.x, wheel.delta_x, wheel.phase, wheel.precise);
                moved |= self.pull(&self.y, wheel.delta_y, wheel.phase, wheel.precise);
            }
            (true, false) => {
                // A sideways strip answers a plain vertical wheel too: a wheel-only mouse cannot
                // express `delta_x`, and a strip that ignored it would never move for most users.
                let delta = if wheel.delta_x != 0.0 {
                    wheel.delta_x
                } else {
                    wheel.delta_y
                };
                moved |= self.pull(&self.x, delta, wheel.phase, wheel.precise);
            }
            (false, true) => moved |= self.pull(&self.y, wheel.delta_y, wheel.phase, wheel.precise),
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
        precise: bool,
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
        if precise {
            // The finger's own distance: placed on arrival, the way a drag places it.
            motion.track(-delta, span);
        } else {
            motion.pull(-delta, LAMBDA_WHEEL, span);
        }
        true
    }

    /// One key press: the platform's table, not a browser's.
    ///
    /// An arrow scrolls *its* axis when that axis moves; the page keys, Space and Option+arrow move
    /// the leading channel a viewport; ⌘↑/⌘↓ go to the ends of the channel the arrow names. Every
    /// code the table does not know bubbles, which is what leaves an app's own binding alive under
    /// a viewport — and `keys=false` makes *every* code bubble, for a viewport that is not the thing
    /// the keyboard should be driving.
    pub(super) fn key(&self, key: &KeyEvent) -> Propagation {
        if !self.keys {
            return Propagation::Bubble;
        }
        let lead = self.lead();
        // A page is a fraction of a viewport, so before one is measured there is nothing to page:
        // `None` makes the page keys bubble instead of travelling a fabricated 0.9 × 600 px. Arrows
        // do not depend on it and still work.
        let page = self
            .extent(lead.is_horizontal())
            .map(|extent| PAGE_FRACTION * extent);
        let page_by = |sign: f32| page.is_some_and(|page| self.step(lead, sign * page));
        // The end of a channel, read before the mutable borrow `aim` takes.
        let end_of = |channel: &ScrollAxisChannel| channel.motion.borrow().max;
        let handled = match (&key.code, self.axes) {
            // ⌘↑/⌘↓ were a line step, which is neither what macOS does nor what an app that bound
            // ⌘↓ for itself expects a viewport sitting on the focus path to leave alone.
            (KeyCode::Up, axes) if key.meta && axes.y => self.aim(&self.y, 0.0),
            (KeyCode::Down, axes) if key.meta && axes.y => self.aim(&self.y, end_of(&self.y)),
            (KeyCode::Left, axes) if key.meta && axes.x => self.aim(&self.x, 0.0),
            (KeyCode::Right, axes) if key.meta && axes.x => self.aim(&self.x, end_of(&self.x)),
            // Option+arrow is a page in every AppKit scroll view — it is the larger step a compact
            // keyboard has no key for, and what Safari and Preview answer.
            (KeyCode::Up, _) if key.alt => page_by(-1.0),
            (KeyCode::Down, _) if key.alt => page_by(1.0),
            (KeyCode::Left, _) if key.alt => page_by(-1.0),
            (KeyCode::Right, _) if key.alt => page_by(1.0),
            (KeyCode::Up, axes) if axes.y => self.step(&self.y, -SCROLL_LINE),
            (KeyCode::Down, axes) if axes.y => self.step(&self.y, SCROLL_LINE),
            (KeyCode::Left, axes) if axes.x => self.step(&self.x, -SCROLL_LINE),
            (KeyCode::Right, axes) if axes.x => self.step(&self.x, SCROLL_LINE),
            (KeyCode::PageUp, _) => page_by(-1.0),
            (KeyCode::PageDown, _) => page_by(1.0),
            // Space pages down and Shift+Space back, in a viewing context. A focused text run keeps
            // its own Space: the run consumes the key before this walk reaches a viewport.
            (KeyCode::Char(' '), _) => {
                if key.shift {
                    page_by(-1.0)
                } else {
                    page_by(1.0)
                }
            }
            (KeyCode::Home, _) => self.aim(lead, 0.0),
            (KeyCode::End, _) => self.aim(lead, end_of(lead)),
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
