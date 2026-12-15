// Responsibility: Scroll state, the client's handle on two axis channels, viewport publication, and configuration enums.
#![allow(clippy::too_many_arguments)] // The reveal helper takes the complete reveal configuration.

use super::axes::ScrollAxes;
use super::channel::{use_scroll_channel, ScrollAxisChannel};
/// The bar's style is the widget's own vocabulary: the prop, the inherited default and an app's
/// choice are the same enum, so a viewport never translates between two of them.
pub use super::style::ScrollerStyle;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::{Direction, ResolvedRect};
use riode_core::reactive::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Where a scroll view's viewport actually is, published once the view mounts.
///
/// A `ScrollHandle` outlives the question "is this target on screen": the view owns its viewport
/// ref and hands it here, so a client that only holds the handle can still measure. The axes ride
/// along because an offset is a scalar and the caller must know which way it points — and whether
/// it may point two ways at once.
#[derive(Clone)]
pub struct ScrollViewport {
    /// The clipping viewport, in window coordinates.
    pub viewport: ElementRef,
    /// Which channels this viewport moves along.
    pub axes: ScrollAxes,
}

/// The client's grip on a scroll viewport: two axis channels and the viewport they move.
///
/// The *state* is the shared [`ScrollMotion`](super::ScrollMotion) inside each channel, not these
/// signals: the signals are published mirrors, so a caller can read the offset and the speed without
/// being able to desynchronise the physics.
///
/// `offset()`, `max()` and `velocity()` speak for the **leading** channel — vertical when the
/// viewport moves vertically, horizontal when it does not — so the one-axis code that reads them
/// keeps meaning what it meant. A two-axis viewport steers both through [`ScrollHandle::x`] and
/// [`ScrollHandle::y`].
#[derive(Clone)]
pub struct ScrollHandle {
    /// The horizontal channel.
    pub x: ScrollAxisChannel,
    /// The vertical channel.
    pub y: ScrollAxisChannel,
    axes: Rc<Cell<ScrollAxes>>,
    viewport: Rc<RefCell<Option<ScrollViewport>>>,
    /// Whether the one-time report for a handle bound by more than one viewport has been printed.
    reported_shared: Rc<Cell<bool>>,
}

impl ScrollHandle {
    /// Which channels this viewport moves along.
    pub fn axes(&self) -> ScrollAxes {
        self.axes.get()
    }

    /// Which way the leading channel points.
    pub fn axis(&self) -> Direction {
        self.axes.get().main()
    }

    /// The channel `offset()`, `max()` and `velocity()` report.
    fn lead(&self) -> &ScrollAxisChannel {
        if self.axes.get().y {
            &self.y
        } else {
            &self.x
        }
    }

    /// The enabled channels, each with whether it is horizontal.
    pub fn channels(&self) -> impl Iterator<Item = (bool, &ScrollAxisChannel)> {
        let axes = self.axes.get();
        let x = axes.x.then_some((true, &self.x));
        let y = axes.y.then_some((false, &self.y));
        x.into_iter().chain(y)
    }

    /// The offset the leading channel is showing.
    pub fn offset(&self) -> Signal<f32> {
        self.lead().offset
    }

    /// The largest legal offset along the leading channel.
    pub fn max(&self) -> Signal<f32> {
        self.lead().max
    }

    /// The speed along the leading channel, logical px/s.
    pub fn velocity(&self) -> Signal<f32> {
        self.lead().velocity
    }

    /// Scrolls the leading channel immediately, cancelling any smooth scroll in flight.
    pub fn scroll_to(&self, offset: f32) {
        self.lead().scroll_to(offset);
    }

    pub fn scroll_by(&self, delta: f32) {
        self.lead().scroll_by(delta);
    }

    /// Places both channels at once: `scroll_to` for a viewport that moves two ways.
    pub fn scroll_to_xy(&self, x: f32, y: f32) {
        self.x.scroll_to(x);
        self.y.scroll_to(y);
    }

    pub fn scroll_to_index(&self, index: usize, row_size: f32) {
        self.lead().scroll_to(index as f32 * row_size.max(1.0));
    }

    pub fn scroll_into_view(&self, rect_pos: f32, rect_size: f32, view_size: f32) {
        let lead = self.lead();
        let cur = lead.offset.get();
        let next = if rect_pos < cur {
            rect_pos
        } else if rect_pos + rect_size > cur + view_size {
            rect_pos + rect_size - view_size
        } else {
            return;
        };
        lead.scroll_to(next.clamp(0.0, lead.max.get().max(0.0)));
    }

    /// Glides the leading channel to an offset, retargeting if one is already in flight.
    ///
    /// The curve lives in the scroll view's own clamp rather than here: that is the only place that
    /// knows `dt`, the live `max`, and whether the user has grabbed the view since. Aiming keeps the
    /// current velocity, so a reveal that interrupts a fling does not restart from a standstill.
    pub fn animate_to(&self, offset: f32) {
        self.lead().animate_to(offset);
    }

    /// Whether a smooth scroll is still in flight, on either channel.
    pub fn is_animating(&self) -> bool {
        self.x.is_animating() || self.y.is_animating()
    }

    /// Feeds a drag-autoscroll speed to the leading channel, or releases it.
    pub fn crawl(&self, speed: f32) {
        self.lead().crawl(speed);
    }

    /// Stops both channels where they are.
    pub fn stop(&self) {
        self.x.stop();
        self.y.stop();
    }

    /// Brings `rect` (window coordinates) into the viewport on every enabled channel.
    ///
    /// `margin` insets the visible band so a target does not land flush against the edge; it is
    /// clamped to half the viewport so a small viewport cannot invert the band. Returns whether any
    /// channel moved — a client retrying a nested chain uses that to know when to stop.
    ///
    /// `smooth: false` jumps instead, which is what a reduced-motion preference asks for.
    pub fn reveal(&self, rect: ResolvedRect, margin: f32, smooth: bool) -> bool {
        let Some(view) = self.viewport_rect() else {
            return false;
        };
        let mut moved = false;
        for (_, channel) in self.channels() {
            moved |= channel
                .reveal_in()
                .rect(rect)
                .viewport(view)
                .margin(margin)
                .smooth(smooth)
                .call();
        }
        moved
    }

    /// The window rect of the viewport, once the view has published and laid out.
    pub fn viewport_rect(&self) -> Option<ResolvedRect> {
        self.viewport.borrow().as_ref()?.viewport.rect()
    }

    /// Publishes the viewport geometry. Called by the scroll view once it owns its refs.
    ///
    /// One handle may be bound by several viewports — that is how a table keeps its header over its
    /// body — and the channels are shared, so the *offset* needs no arbitration. The convenience
    /// readings do: `axes()`, `offset()`, `viewport_rect()` and `reveal()` describe **one** box, and
    /// the box they describe is the most recent one to bind, because a viewport rebuilt after a hot
    /// reload must not leave the handle pointing at the box it replaced. A second live viewport is
    /// therefore reported once, at debug level, rather than silently re-pointing the reading.
    pub(crate) fn publish_viewport(&self, viewport: ElementRef, axes: ScrollAxes) {
        let previous = self.viewport.borrow().as_ref().map(|v| v.viewport.clone());
        if let Some(previous) = previous {
            if !previous.same_target(&viewport) && !self.reported_shared.replace(true) {
                tracing::debug!(
                    "riode: one ScrollHandle is bound by more than one viewport; the offset is \
                     shared, and `axes`, `viewport_rect` and `reveal` speak for the most recent one \
                     — read `handle.x` and `handle.y` to be unambiguous"
                );
            }
        }
        self.axes.set(axes);
        *self.viewport.borrow_mut() = Some(ScrollViewport { viewport, axes });
    }
}

/// Where the offset has to land to bring `rect` inside `viewport`, or `None` when it is already
/// inside the margin band, when the move would be sub-pixel, or when it is pinned at an edge.
///
/// Pure, so the arithmetic that decides where a reveal goes can be tested without a layout pass:
/// the band insets at both ends, the clamp against `max`, and the sub-pixel floor are all policy,
/// and every one of them has a way of being wrong that a scroll view would hide.
pub(crate) fn reveal_goal(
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

/// One handle per scroll viewport, holding both axis channels so a rebuild keeps their motion.
pub fn use_scroll(initial: f32) -> ScrollHandle {
    ScrollHandle {
        // Fixed order, horizontal first: the slots are taken whatever the axis set turns out to be.
        x: use_scroll_channel(Direction::Horizontal, initial),
        y: use_scroll_channel(Direction::Vertical, initial),
        axes: Rc::new(Cell::new(ScrollAxes::Y)),
        viewport: Rc::new(RefCell::new(None)),
        reported_shared: Rc::new(Cell::new(false)),
    }
}

#[cfg(test)]
#[path = "handle_tests.rs"]
mod handle_tests;
