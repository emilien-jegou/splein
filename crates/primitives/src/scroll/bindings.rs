// Responsibility: The scroll viewport input handlers — drag, wheel and keys steering both channels.

use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::motion::{Regime, ScrollMotion, LAMBDA_KEYS, LAMBDA_WHEEL};
use super::snap::ScrollSnap;
use super::track_click::TrackClick;
use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::{Point, ResolvedRect};
use riode_core::input::KeyCode;
use riode_core::input::{ClickInfo, KeyEvent, Propagation, GesturePhase, WheelInfo};
use riode_core::reactive::Signal;
use std::rc::Rc;

/// How far ahead of the offset a wheel or a key may buffer its aim, as a fraction of the viewport.
///
/// A trackpad can deliver a burst of notches in one frame; without a bound, a flick queues a move
/// several seconds long and the view keeps travelling after the hand has stopped.
const AIM_SPAN: f32 = 1.5;

/// A page key moves this fraction of the viewport, so one line of the previous page stays visible.
const PAGE_FRACTION: f32 = 0.9;

/// Each channel's bar geometry: where its thumb sits along its lane, and how long it is.
///
/// Both halves are the clamp's own numbers, published once per channel, and they are the only thing
/// a track click needs to know where the pointer is relative to the thumb.
#[derive(Clone, Copy)]
pub(crate) struct ScrollThumbs {
    horizontal: (Signal<f32>, Signal<f32>),
    vertical: (Signal<f32>, Signal<f32>),
}

impl ScrollThumbs {
    /// Builds both pairs from the two channels' signals, whichever axis set the viewport moves.
    pub(super) fn new(
        horizontal: (Signal<f32>, Signal<f32>),
        vertical: (Signal<f32>, Signal<f32>),
    ) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    /// One lane's `(position, size)`, in that lane's own axis.
    fn of(&self, horizontal: bool) -> (Signal<f32>, Signal<f32>) {
        if horizontal {
            self.horizontal
        } else {
            self.vertical
        }
    }
}

pub(crate) struct ScrollBindings {
    pub(super) axes: ScrollAxes,
    pub(super) x: ScrollAxisChannel,
    pub(super) y: ScrollAxisChannel,
    pub(super) bounce: bool,
    pub(super) gesture: Rc<ScrollGesture>,
    pub(super) key_view: ElementRef,
    /// The content box — where the snap points are read from (T4.5).
    pub(super) content: ElementRef,
    pub(super) snap: ScrollSnap,
    pub(super) snap_offset: f32,
    /// What a click in the track does, before any modifier held over it inverts the answer.
    pub(super) track_click: TrackClick,
    /// Each channel's bar geometry, which its own clamp publishes.
    ///
    /// Per channel, because the bar a click lands on decides what it pages: a two-axis viewport has
    /// one bar on the right and one at the bottom, and reading the *leading* channel's thumb under
    /// the bottom bar paged the other axis.
    pub(super) thumbs: ScrollThumbs,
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
            // The fingers lifted: a band springs home, or a coast begins (`release::end`), and the
            // gesture is over — the next one is again the innermost viewport's to claim.
            self.gesture.release();
            return release::end(self, wheel);
        }
        if wheel.phase == GesturePhase::Started {
            // A streak began. A cancellation that never arrived must not leave the last gesture's
            // claim in place, and a `Started` is the one event that certainly begins a new one.
            self.gesture.release();
        }
        let [dx, dy] = self.travel(wheel);
        if !self.gesture.claimed() {
            // Not this viewport's gesture yet: it takes one only if a channel it scrolls can move the
            // way the delta pushes. Pinned at that edge, it declines and the event travels outward —
            // which is what makes a page under a gallery scroll once the gallery is at its end.
            let wanted =
                (dx != 0.0 && self.can_move(&self.x, dx)) || (dy != 0.0 && self.can_move(&self.y, dy));
            if !wanted {
                return Propagation::Bubble;
            }
            self.gesture.claim();
        }
        if dx != 0.0 {
            self.pull(&self.x, dx, wheel.phase, wheel.precise);
        }
        if dy != 0.0 {
            self.pull(&self.y, dy, wheel.phase, wheel.precise);
        }
        // Claimed, so the gesture stays here even when a channel is pinned and nothing moves: the
        // tail of a fling is the owner's, not a gift to whatever encloses it.
        Propagation::Stop
    }

    /// The delta each channel reads from one wheel event, as `[x, y]`.
    ///
    /// One reading, two readers: the claim decision and the pull must agree about which channel an
    /// event speaks to, or a viewport would claim a gesture it then does nothing with. The sideways
    /// strip answers a plain vertical wheel because a wheel-only mouse cannot express `delta_x`.
    fn travel(&self, wheel: &WheelInfo) -> [f32; 2] {
        match (self.axes.x, self.axes.y) {
            (true, true) => [wheel.delta_x, wheel.delta_y],
            (true, false) => [
                if wheel.delta_x != 0.0 {
                    wheel.delta_x
                } else {
                    wheel.delta_y
                },
                0.0,
            ],
            (false, true) => [0.0, wheel.delta_y],
            (false, false) => [0.0, 0.0],
        }
    }

    /// Whether a channel can still move the way a delta pushes, read exactly as [`Self::pull`] reads
    /// it: positive delta pulls toward zero, negative pulls toward the end.
    ///
    /// A bouncing viewport always says yes, and that is the platform's answer rather than a loophole:
    /// a band that stretches is how a viewport tells the reader it is at its end, so handing the
    /// gesture outward mid-fling would scroll the page out from under it.
    fn can_move(&self, channel: &ScrollAxisChannel, delta: f32) -> bool {
        let motion = channel.motion.borrow();
        if motion.max <= 0.0 {
            return false;
        }
        if self.bounce {
            return true;
        }
        if delta > 0.0 {
            motion.x > 0.0
        } else {
            motion.x < motion.max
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
    /// a viewport. A viewport that declines the keyboard never reaches here: `no-keybinds` leaves the
    /// handler unregistered (`gesture::scroll_viewport_group`), which is structural rather than a
    /// check nobody can see.
    pub(super) fn key(&self, key: &KeyEvent) -> Propagation {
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
        let Some(v) = self.key_view.rect() else {
            return;
        };
        let Some(channel) = self.clicked_channel(info.position, v) else {
            return;
        };
        let max = channel.motion.borrow().max;
        if max <= 0.0 {
            return;
        }
        let horizontal = channel.is_horizontal();
        // How far along *this* channel's lane the click landed, against the lane's length.
        let along = if horizontal {
            info.position.x - v.x
        } else {
            info.position.y - v.y
        };
        let length = (if horizontal { v.width } else { v.height }).max(1.0);
        let (thumb_pos, thumb_size) = self.thumbs.of(horizontal);
        // The modifier inverts the preference rather than naming a behaviour, which is the desktop
        // rule: someone who set "jump to the spot" gets one page out of it, and someone who left the
        // default gets one jump.
        let mode = if info.alt {
            self.track_click.inverted()
        } else {
            self.track_click
        };
        match mode {
            TrackClick::Page => {
                // Toward the pointer, measured against the middle of the thumb: before it pages
                // back, after it pages on. The thumb's own extent is what says where "before" stops.
                let before = along < thumb_pos.get() + thumb_size.get() * 0.5;
                let step = if before {
                    -PAGE_FRACTION * length
                } else {
                    PAGE_FRACTION * length
                };
                let span = self.aim_span(horizontal);
                channel.motion.borrow_mut().nudge(step, LAMBDA_KEYS, span);
            }
            TrackClick::Spot => {
                // The inverse of what the clamp publishes (`thumb_pos = THUMB_EDGE + offset / max *
                // travel`): put the thumb's middle where the pointer is, so the clicked place in the
                // document comes to the pointer. `scroll_to`, not `animate_to`: "jump to the spot"
                // jumps, and a glide would read as the pager it is not.
                let travel = (length - 2.0 * THUMB_EDGE - thumb_size.get()).max(0.0);
                let target = if travel <= 0.0 {
                    0.0
                } else {
                    (along - THUMB_EDGE - thumb_size.get() * 0.5) / travel * max
                };
                channel.scroll_to(target);
            }
        }
    }

    /// Which channel a click at `point` pages, decided by the band it landed in.
    ///
    /// The band, not the axis order: a bar is a rectangle on one edge of the viewport, so the edge
    /// names the channel. A click in neither band is a click on the content, and a band whose channel
    /// the viewport does not move is not a bar at all.
    ///
    /// The corner belongs to the horizontal bar, because a tie has to break somewhere and the
    /// horizontal lane is the one a corner-click in a two-axis pane is reaching for.
    fn clicked_channel(&self, point: Point, v: ResolvedRect) -> Option<&ScrollAxisChannel> {
        if point.y >= v.y + v.height - TRACK_ZONE && self.axes.x {
            return Some(&self.x);
        }
        if point.x >= v.x + v.width - TRACK_ZONE && self.axes.y {
            return Some(&self.y);
        }
        None
    }
}

#[cfg(test)]
#[path = "bindings_tests.rs"]
mod bindings_tests;
