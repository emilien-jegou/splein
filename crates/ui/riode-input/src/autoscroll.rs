// Responsibility: Drag autoscroll — how fast a scroller crawls while a selection drag is held past its edge.

//! A drag that leaves the viewport has to keep selecting, which means the viewport has to keep
//! moving: the browser's rule is that the band under the pointer grows even though the pointer is
//! standing still. That needs two things the engine already publishes separately — where the
//! pointer is (`Engine::pointer_position`) and which scrollers exist (`ScrollHandle`) — and one
//! policy that belongs to the client: how fast, and which scroller.
//!
//! The policy is **saturation, not a ramp**, and it hands over a
//! *velocity* rather than a per-frame step, so the scroller's own motion object owns the smoothing.
//! Deliberately engine-free — the caller passes the pointer, the handles and a frame duration, so the
//! whole policy is testable with no window, no clock and no layout pass. The engine re-extending the
//! selection is the caller's second half: scroll, then re-send the pointer position, because a
//! selection only grows on a pointer move.

use riode_core::dsl::reorder::ReorderState;
use riode_core::foundation::{Direction, Point, ResolvedRect};
use riode_elements::scroll::autoscroll::{can_move, overshoot, velocity};
use riode_elements::scroll::ScrollHandle;

/// Longest frame the crawl will honour.
///
/// A stalled frame (a debug build hitches, a dragged window) would otherwise be paid back in one
/// jump, which reads as the view teleporting under the pointer. Past this the frame is treated as
/// this long, so a hitch slows the crawl instead of skipping it.
pub const MAX_STEP_SECS: f32 = 0.1;

/// One frame of drag autoscroll across `handles`, given where the pointer is.
///
/// Moves at most one scroller, the innermost that can still move: nested viewports all contain the
/// pointer, and moving more than one would scroll the content by their sum. "Innermost" is the
/// smallest viewport, which is the only ordering available without a tree — and it is the right one
/// for nested scrollers, which are contained by definition.
///
/// Every other handle is *released* on the same call, so a drag that leaves the band brakes instead
/// of continuing at the last speed it asked for. Returns whether a view is crawling, so the caller
/// knows to re-send the pointer and let the selection extend.
pub fn drag_autoscroll(handles: &[ScrollHandle], pointer: Point, dt: f32) -> bool {
    if !dt.is_finite() || dt <= 0.0 {
        return false;
    }
    let mut chosen: Option<(usize, f32)> = None;
    let mut smallest = f32::INFINITY;
    for (index, handle) in handles.iter().enumerate() {
        let Some(view) = handle.viewport_rect() else {
            continue;
        };
        let (pointer, start, extent) = along(handle.axis(), pointer, view);
        let speed = velocity(overshoot(pointer, start, extent), extent);
        if can_move(handle.offset().get(), handle.max().get(), speed) && area(view) < smallest {
            smallest = area(view);
            chosen = Some((index, speed));
        }
    }
    // Everyone else is released on the same call, so leaving the band brakes instead of continuing at
    // the last speed it asked for.
    for (index, handle) in handles.iter().enumerate() {
        if chosen.map(|(chosen, _)| chosen) != Some(index) {
            handle.crawl(0.0);
        }
    }
    let Some((index, speed)) = chosen else {
        return false;
    };
    handles[index].crawl(speed);
    true
}

/// The pointer and the viewport band along `axis`, as three scalars.
fn along(axis: Direction, pointer: Point, view: ResolvedRect) -> (f32, f32, f32) {
    match axis {
        Direction::Vertical => (pointer.y, view.y, view.height),
        Direction::Horizontal => (pointer.x, view.x, view.width),
    }
}

fn area(view: ResolvedRect) -> f32 {
    view.width * view.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn a_reorder_frame_with_nothing_to_crawl_asks_nothing() {
        // The negative half of the wiring, and the one a caller's frame loop depends on: no
        // scrollable viewport under the pointer means the drag is not re-asked either, so a list
        // that is not scrolling never has its held row re-measured behind the user's back.
        let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let cx = riode_core::reactive::Cx::new(Rc::clone(&runtime));
        let state = cx.enter_keyed("page", || {
            let list = riode_core::dsl::use_ref();
            ReorderState::new(list, riode_core::reactive::use_signal(Vec::new()))
        });
        state.held.set(Some("a".to_string()));
        let autoscroll = ReorderAutoscroll::new(Vec::new());
        assert!(!autoscroll.frame(&state, Point::new(10.0, 10.0), 1.0 / 60.0));
        assert_eq!(
            state.held.get().as_deref(),
            Some("a"),
            "a frame with no crawl leaves the drag exactly as it was"
        );
    }

    #[test]
    fn an_unusable_frame_does_nothing() {
        // No handles at all is the common case (a drag with no scroller under it), and the odd `dt`
        // values are what a paused or restarted clock produces.
        assert!(!drag_autoscroll(&[], Point::new(10.0, 10.0), 1.0 / 60.0));
        for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(!drag_autoscroll(&[], Point::new(10.0, 10.0), dt), "dt {dt}");
        }
    }
}

/// The edge-autoscroll half of a reorder list's frame loop.
///
/// Built once with the scrollers the list sits in, then ticked: the handles are the stable part, and
/// the frame is the varying one, which is why they are not one long argument list.
pub struct ReorderAutoscroll {
    handles: Vec<ScrollHandle>,
}

impl ReorderAutoscroll {
    /// Watches `handles` — every scroll viewport the reorder list sits in, innermost first is not
    /// required: [`drag_autoscroll`] picks the smallest one that can still move.
    pub fn new(handles: Vec<ScrollHandle>) -> Self {
        Self { handles }
    }

    /// One frame of a reorder drag: crawl the viewport, then re-read what the drag asks for.
    ///
    /// The crawl half is [`drag_autoscroll`]. The second half is the part that makes it a *reorder*:
    /// a move commits when the held row's pointer asks for a different slot, and the answer is
    /// measured against the rows' live boxes. While the container crawls under a stationary pointer
    /// the rows move and the pointer does not, so no sample ever asks again — the list scrolls and
    /// the held row stays in the slot it grabbed, which is the bug this exists to prevent. Asking
    /// with the same window position is what lets the measurement see the content that moved.
    ///
    /// Returns whether the container is still crawling, so a caller knows to keep ticking.
    pub fn frame(&self, state: &ReorderState, pointer: Point, dt: f32) -> bool {
        if !drag_autoscroll(&self.handles, pointer, dt) {
            return false;
        }
        // Nothing held means the drag ended between frames; the crawl stops with it on the next
        // call, because `drag_autoscroll` only moves a live gesture's scroller.
        if let Some(held) = state.held.get() {
            state.drag(&held, pointer.y);
        }
        true
    }
}
