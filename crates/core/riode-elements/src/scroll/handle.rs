// Responsibility: Scroll signal state, programmatic and smooth scroll handles, viewport publication, and configuration enums.
#![allow(clippy::too_many_arguments)] // The reveal helper takes the complete reveal configuration.

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::{Direction, ResolvedRect};
use riode_core::reactive::{use_signal, Signal};
use std::cell::{Cell, RefCell};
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

#[derive(Clone)]
pub struct ScrollHandle {
    pub offset: Signal<f32>,
    pub max: Signal<f32>,
    /// Where a smooth scroll is heading. Owned here so a request from outside the view reaches
    /// the clamp that runs the animation, and cleared by the clamp when it arrives.
    target: Rc<Cell<Option<f32>>>,
    viewport: Rc<RefCell<Option<ScrollViewport>>>,
}

impl ScrollHandle {
    /// Scrolls immediately, cancelling any smooth scroll in flight.
    pub fn scroll_to(&self, offset: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_to").entered());
        self.target.set(None);
        self.offset.set(offset);
    }

    pub fn scroll_by(&self, delta: f32) {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("ScrollHandle::scroll_by").entered());
        self.target.set(None);
        self.offset.set(self.offset.get() + delta);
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
    /// The curve lives in the scroll view's own clamp (`ScrollClamp::resolve_target`) rather than
    /// here: that is the only place that knows `dt`, the current `max`, and whether the user has
    /// grabbed the view since.
    pub fn animate_to(&self, offset: f32) {
        self.target.set(Some(offset.clamp(0.0, self.max.get().max(0.0))));
    }

    /// Whether a smooth scroll is still in flight.
    pub fn is_animating(&self) -> bool {
        self.target.get().is_some()
    }

    /// Stops a smooth scroll where it is.
    pub fn stop(&self) {
        self.target.set(None);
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

    /// The clamp's shared target cell.
    pub(crate) fn target_cell(&self) -> Rc<Cell<Option<f32>>> {
        Rc::clone(&self.target)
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

pub fn use_scroll(initial: f32) -> ScrollHandle {
    ScrollHandle {
        offset: use_signal(initial),
        max: use_signal(0.0),
        target: Rc::new(Cell::new(None)),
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
mod tests {
    use super::*;
    use riode_core::reactive::ReactiveRuntime;

    /// A handle at offset 0 with `max` 400, on a runtime the caller keeps alive — a `Signal` is a
    /// copy handle and does not hold its engine.
    fn setup(runtime: &Rc<RefCell<ReactiveRuntime>>) -> ScrollHandle {
        ScrollHandle {
            offset: Signal::new(Rc::clone(runtime), 0.0),
            max: Signal::new(Rc::clone(runtime), 400.0),
            target: Rc::new(Cell::new(None)),
            viewport: Rc::new(RefCell::new(None)),
        }
    }

    const VIEW: ResolvedRect = ResolvedRect {
        x: 0.0,
        y: 100.0,
        width: 400.0,
        height: 400.0,
    };

    fn row(y: f32, height: f32) -> ResolvedRect {
        ResolvedRect::new(0.0, y, 400.0, height)
    }

    /// A handle that was never mounted has no viewport, so a reveal cannot measure and must not
    /// move anything. The controller relies on this: it retries next frame instead of scrolling
    /// against a guess.
    #[test]
    fn reveal_without_a_published_viewport_is_a_no_op() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let handle = setup(&runtime);
        assert!(!handle.reveal(row(900.0, 20.0), 8.0, true));
        assert_eq!(handle.offset.get(), 0.0);
        assert!(!handle.is_animating());
    }

    /// A stop below the fold pushes the offset by exactly the overshoot past the trailing margin.
    #[test]
    fn a_stop_below_the_band_scrolls_down_by_its_overshoot() {
        // Band is 108..492 in window space. A 20px row at y=600 overshoots by 128.
        let goal = reveal_goal(row(600.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0);
        assert_eq!(goal, Some(128.0));
    }

    /// Above the fold is the mirror: the row's top becomes the leading margin.
    #[test]
    fn a_stop_above_the_band_scrolls_up_to_the_leading_margin() {
        // Row top at y=60 is 48 above the leading margin at 108.
        let goal = reveal_goal(row(60.0, 20.0), VIEW, Direction::Vertical, 100.0, 400.0, 8.0);
        assert_eq!(goal, Some(52.0));
    }

    /// Inside the band is nothing to do — including a stop that is visible but only just.
    #[test]
    fn a_stop_inside_the_band_is_left_alone() {
        assert_eq!(
            reveal_goal(row(200.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
            None
        );
    }

    #[test]
    fn the_goal_never_leaves_the_scrollable_range() {
        // Far past the end clamps to max rather than asking for a negative offset.
        assert_eq!(
            reveal_goal(row(5_000.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
            Some(400.0)
        );
        // A row above the content start clamps at 0.
        assert_eq!(
            reveal_goal(row(0.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
            None
        );
    }

    /// Half a pixel is where the move stops being worth a spring: 0.2px of overshoot is left
    /// alone, 0.6px is not.
    #[test]
    fn a_sub_pixel_move_is_not_worth_starting() {
        assert_eq!(
            reveal_goal(row(472.2, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
            None
        );
        let goal = reveal_goal(row(472.6, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0);
        assert!((goal.unwrap() - 0.6).abs() < 0.001, "goal was {goal:?}");
    }

    /// The horizontal axis reads x/width and ignores y entirely.
    #[test]
    fn the_horizontal_axis_measures_widths() {
        let view = ResolvedRect::new(0.0, 0.0, 300.0, 100.0);
        let wide = ResolvedRect::new(400.0, 0.0, 50.0, 20.0);
        assert_eq!(
            reveal_goal(wide, view, Direction::Horizontal, 0.0, 500.0, 8.0),
            Some(158.0)
        );
    }

    #[test]
    fn animate_to_clamps_and_stop_cancels() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let handle = setup(&runtime);
        handle.animate_to(2_000.0);
        assert_eq!(handle.target.get(), Some(400.0));
        assert!(handle.is_animating());
        handle.stop();
        assert!(!handle.is_animating());
    }
}
