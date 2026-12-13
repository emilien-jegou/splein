// Single responsibility: Post-layout scroll settlement, motion publication, and scrollbar thumb animation.

use super::motion::{damp, Regime, ScrollMotion};
use super::report::ScrollReport;
use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::Direction;
use riode_core::reactive::{Readable, Signal, Ticker};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Where a gesture started, one offset per channel, so a two-axis drag records both.
///
/// The old shape also carried a `locked_out` flag: the cross-axis veto that abandoned the whole
/// gesture once the other axis won a sample. It is gone — a page scrolls by `delta.y` however much
/// sideways slip a finger has.
#[derive(Clone)]
pub(crate) struct ScrollGesture {
    start_x: Cell<f32>,
    start_y: Cell<f32>,
    /// Whether this viewport has taken the wheel gesture that is in flight.
    ///
    /// The rule a nested pair needs. A gesture is one continuous stream — a trackpad fling, a wheel
    /// notch, a drag — and the first delta decides who owns it: the innermost viewport that can
    /// actually move. From then on every delta of that gesture is the owner's, including the ones
    /// that arrive after it reaches an edge, where it bands or does nothing. Without that, the tail
    /// of a fling is handed to the enclosing viewport frame by frame: the inner one is left
    /// mid-coast while the outer accelerates from deltas the inner was still using.
    claimed: Cell<bool>,
}

impl ScrollGesture {
    pub(crate) fn new() -> Self {
        Self {
            start_x: Cell::new(0.0),
            start_y: Cell::new(0.0),
            claimed: Cell::new(false),
        }
    }

    /// Whether this viewport owns the gesture in flight.
    pub(crate) fn claimed(&self) -> bool {
        self.claimed.get()
    }

    /// Takes the gesture: from here on it does not travel outward.
    pub(crate) fn claim(&self) {
        self.claimed.set(true);
    }

    /// Gives the gesture up, because it ended or a new one began.
    pub(crate) fn release(&self) {
        self.claimed.set(false);
    }

    /// The start offset cell for one axis. A drag and its thumb write the same cell.
    pub(crate) fn start(&self, horizontal: bool) -> &Cell<f32> {
        if horizontal {
            &self.start_x
        } else {
            &self.start_y
        }
    }
}

pub(crate) struct ScrollPump {
    pub cell: Weak<ScrollClamp>,
}

#[derive(Clone, Copy)]
struct ThumbMetrics {
    view_extent: f32,
    content_extent: f32,
    max: f32,
    current: f32,
    dt: f32,
}

impl ScrollPump {
    /// Whether this channel still wants frames — read from the clamp's own fields only, never from a
    /// signal: the caller holds the runtime's borrow (`Ticker::is_active`).
    fn live(cell: &ScrollClamp) -> bool {
        let motion = cell.motion.borrow();
        if motion.is_active() {
            return true;
        }
        let shown = cell.publish(&motion);
        drop(motion);
        if shown < 0.0 || shown > cell.last_max.get() {
            return true;
        }
        if !(cell.style.shown() && cell.last_max.get() > 0.0) {
            return false;
        }
        let op = cell.last_op.get();
        let thickness =
            (cell.last_thumb_w.get() - cell.thickness_target()).abs() > 0.01;
        (op > 0.0 && op < THUMB_ALPHA) || thickness || cell.idle.get() < FADE_DELAY + FADE_TIME
    }
}

impl Ticker for ScrollPump {
    fn advance(&mut self, _dt: f32) -> bool {
        self.cell.upgrade().is_some()
    }

    fn is_active(&self) -> bool {
        self.cell.upgrade().is_some_and(|c| Self::live(&c))
    }
}

pub(crate) struct ScrollClamp {
    pub direction: Direction,
    /// One axis of motion: the offset, the velocity, and what is steering them (§15.2). The single
    /// source of truth for both — a `Signal`-only offset is why a retarget used to kill a fling.
    pub motion: Rc<RefCell<ScrollMotion>>,
    pub offset: Signal<f32>,
    pub velocity: Signal<f32>,
    pub max: Signal<f32>,
    pub bounce: bool,
    pub viewport: ElementRef,
    pub content: ElementRef,
    pub thumb_pos: Signal<f32>,
    pub thumb_size: Signal<f32>,
    pub thumb_travel: Signal<f32>,
    pub thumb_op: Signal<f32>,
    /// The thumb's width, eased between [`THUMB_WIDTH`] and [`THUMB_WIDTH_HOVER`]: macOS animates
    /// the thickness, and a bar that jumped between two widths reads as a glitch at 120 Hz.
    pub thumb_w: Signal<f32>,
    /// The width the signal last published, so the liveness question can be answered without
    /// reading a signal: `is_active` is asked under the runtime's own borrow, and a `Signal::get`
    /// there is a `RefCell already borrowed` panic.
    pub last_thumb_w: Cell<f32>,
    pub last_max: Cell<f32>,
    pub last_op: Cell<f32>,
    pub reveal: Cell<f32>,
    pub idle: Cell<f32>,
    /// Whether the pointer is over the **bar** — not over the viewport.
    ///
    /// These are different questions and the bar needs the narrower one: a pointer resting on the
    /// content must let the overlay fade (that is what "overlay" means), while a pointer on the bar
    /// keeps it lit and thickens it. Wiring the viewport's own enter/leave here is what made the
    /// overlay behave like a permanent bar.
    pub bar_hovered: Rc<Cell<bool>>,
    /// The bar's style, resolved at the moment the decision is made: `Automatic` reads the last
    /// input device, which can change between two frames.
    pub style: ScrollerStyle,
    /// The pair reporter, shared with the viewport's other channel.
    pub report: Rc<ScrollReport>,
    pub last_emitted: Cell<f32>,
    pub primed: Cell<bool>,
    pub(super) ticker_generation: Cell<Option<u64>>,
}

impl ScrollClamp {
    pub(crate) fn ensure_ticker(self: &Rc<Self>, force: bool) {
        let runtime = self.offset.runtime();
        let generation = runtime.borrow().current_build_gen();
        if !force && self.ticker_generation.get() == generation {
            return;
        }
        self.offset.attach(Box::new(ScrollPump {
            cell: Rc::downgrade(self),
        }));
        self.ticker_generation.set(generation);
    }

    /// The offset to draw: the motion's `x`, banded when this viewport bounces.
    fn publish(&self, motion: &ScrollMotion) -> f32 {
        if self.bounce {
            motion.shown()
        } else {
            motion.x.clamp(0.0, motion.max.max(0.0))
        }
    }

    /// One post-layout frame: refresh the bounds, advance the motion, publish the offset.
    pub(crate) fn resolve(&self, dt: f32) {
        let (Some(view), Some(content)) = (self.viewport.rect(), self.content.rect()) else {
            return;
        };
        let prior_offset = self.offset.get();
        let prior_max = self.last_max.get();
        let (view_extent, content_extent) = match self.direction {
            Direction::Vertical => (view.height, content.height),
            Direction::Horizontal => (view.width, content.width),
        };
        let max = (content_extent - view_extent).max(0.0);
        self.max.set_if_changed(max);
        self.last_max.set(max);
        let mut motion = self.motion.borrow_mut();
        motion.max = max;
        motion.viewport = view_extent.max(1.0);
        // The motion decides what a wheel may aim at, and only this frame knows the axis bounces.
        // Refreshed beside `max` and `viewport` for the same reason: the feel follows the live
        // viewport, not the one that existed at mount.
        motion.bounce = self.bounce;
        // An offset written from outside while nothing is moving is an intent, not a fight: adopt it,
        // so an app may still drive this signal directly.
        if motion.regime == Regime::Idle && prior_offset.is_finite() {
            let shown = self.publish(&motion);
            if (prior_offset - shown).abs() > 1e-4 {
                motion.place(prior_offset);
            }
        }
        motion.step(dt, max, view_extent);
        let current = self.publish(&motion);
        let velocity = motion.v;
        drop(motion);
        self.offset.set_if_changed(current);
        self.velocity.set_if_changed(velocity);
        if current != prior_offset || max != prior_max {
            riode_core::runtime::frame_trace::event(
                "scroll.resolve",
                format_args!(
                    "direction={:?} offset={prior_offset:.2}->{current:.2} max={prior_max:.2}->{max:.2} viewport={view_extent:.1} content={content_extent:.1} velocity={velocity:.2}",
                    self.direction,
                ),
            );
        }
        if !self.primed.get() {
            self.primed.set(true);
            self.last_emitted.set(current);
        } else if current != self.last_emitted.get() {
            self.last_emitted.set(current);
            self.idle.set(0.0);
            // The channel reports its own axis; the shared reporter decides when the *pair* changed, so
            // a two-axis viewport fires one callback carrying both offsets instead of two carrying one.
            self.report
                .note(self.direction == Direction::Horizontal, current);
        } else {
            self.idle.set(self.idle.get() + dt);
        }
        if self.style.shown() {
            self.update_thumbs(ThumbMetrics {
                view_extent,
                content_extent,
                max,
                current,
                dt,
            });
        }
    }

    /// The width the thumb is easing toward.
    fn thickness_target(&self) -> f32 {
        if self.bar_hovered.get() {
            THUMB_WIDTH_HOVER
        } else {
            THUMB_WIDTH
        }
    }

    fn update_thumbs(&self, metrics: ThumbMetrics) {
        let ThumbMetrics {
            view_extent,
            content_extent,
            max,
            current,
            dt,
        } = metrics;
        let lane = (view_extent - 2.0 * THUMB_EDGE).max(0.0);
        // Total by construction: `f32::clamp` PANICS on inverted bounds, and a
        // resize transient can hand this a viewport smaller than THUMB_MIN
        // (every resize frame then dies, the scene freezes, and the panic
        // churn reads as lag). The floor only bows when the track itself is
        // smaller than the minimum thumb; the lane clamp has the last word.
        let thumb_size = if max <= 0.0 {
            0.0
        } else {
            (view_extent * view_extent / content_extent)
                .max(THUMB_MIN)
                .min(view_extent.max(THUMB_MIN))
                .max(0.0)
                .min(lane)
        };
        self.thumb_size.set_if_changed(thumb_size);
        let travel = (lane - thumb_size).max(0.0);
        self.thumb_travel.set_if_changed(travel);
        let pos = if max <= 0.0 {
            0.0
        } else {
            THUMB_EDGE + current.clamp(0.0, max) / max * travel
        };
        self.thumb_pos.set_if_changed(pos);

        let target = if max <= 0.0 {
            0.0
        } else if !self.style.fades() || self.bar_hovered.get() {
            // `Always` (or a hidden bar, which draws nothing anyway) keeps full opacity; an overlay
            // holds while the pointer is on the bar and otherwise fades on `idle`.
            THUMB_ALPHA
        } else {
            let idle = self.idle.get();
            if idle < FADE_DELAY {
                THUMB_ALPHA
            } else if idle >= FADE_DELAY + FADE_TIME {
                0.0
            } else {
                THUMB_ALPHA * (1.0 - (idle - FADE_DELAY) / FADE_TIME)
            }
        };

        let op = if target > 0.0 && self.last_op.get() == 0.0 {
            self.reveal.set(self.reveal.get() + dt);
            (THUMB_ALPHA * self.reveal.get() / FADE_IN).min(target)
        } else {
            if target == 0.0 {
                self.reveal.set(0.0);
            }
            target
        };
        self.thumb_op.set_if_changed(op);
        self.last_op.set(op);
        // The pointer on the bar thickens it, and only the pointer on the bar does: content hover is
        // not a reason to grow a control that is not under the pointer.
        let w = damp(self.thumb_w.get(), self.thickness_target(), LAMBDA_THICK, dt);
        self.thumb_w.set_if_changed(w);
        self.last_thumb_w.set(w);
    }
}

#[cfg(test)]
#[path = "clamp_tests.rs"]
mod clamp_tests;
