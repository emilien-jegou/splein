// Responsibility: Drag autoscroll — how fast a scroller crawls while a selection drag is held past its edge.

//! A drag that leaves the viewport has to keep selecting, which means the viewport has to keep
//! moving: the browser's rule is that the band under the pointer grows even though the pointer is
//! standing still. That needs two things the engine already publishes separately — where the
//! pointer is (`Engine::pointer_position`) and which scrollers exist (`ScrollHandle`) — and one
//! policy that belongs to the client: how fast, and which scroller.
//!
//! Deliberately engine-free. The caller passes the pointer, the handles and a frame duration, so the
//! whole policy is testable with no window, no clock and no layout pass. The engine re-extending the
//! selection is the caller's second half: scroll, then re-send the pointer position, because a
//! selection only grows on a pointer move.

use riode_core::foundation::{Direction, Point, ResolvedRect};
use riode_elements::scroll::ScrollHandle;

/// The zone just inside a viewport edge that already crawls.
///
/// Browsers autoscroll before the pointer leaves the box, not only after: holding a drag a couple of
/// pixels from the edge is how a slow precise extension is done, and requiring an exit to the window
/// margin first would make it impossible.
pub const EDGE_BAND: f32 = 12.0;

/// How far past the band the pointer travels before the crawl reaches [`MAX_SPEED`].
pub const RAMP: f32 = 60.0;

/// Top speed, logical px per second — about a viewport a second at a typical size.
pub const MAX_SPEED: f32 = 1400.0;

/// Longest frame the crawl will honour.
///
/// A stalled frame (a debug build hitches, a dragged window) would otherwise be paid back in one
/// jump, which reads as the view teleporting under the pointer. Past this the frame is treated as
/// this long, so a hitch slows the crawl instead of skipping it.
pub const MAX_STEP_SECS: f32 = 0.1;

/// The sub-pixel slack below which a scroller counts as pinned.
///
/// A scroller at its end would otherwise be asked to move every frame for the rest of the drag and
/// never move, which keeps the window repainting at the pacer's rate for nothing.
const PINNED: f32 = 0.5;

/// How far the pointer sits outside the crawl band, signed along the axis: negative towards the
/// start, positive towards the end, zero inside the band.
pub fn overshoot(pointer: f32, start: f32, extent: f32) -> f32 {
    let lead = start + EDGE_BAND;
    let trail = start + extent - EDGE_BAND;
    // A viewport too small to hold both bands collapses to its centre, so the two ends cannot
    // cross and a tiny scroller still crawls in the direction the pointer is on.
    let (lead, trail) = if lead <= trail {
        (lead, trail)
    } else {
        let centre = start + extent * 0.5;
        (centre, centre)
    };
    if pointer < lead {
        pointer - lead
    } else if pointer > trail {
        pointer - trail
    } else {
        0.0
    }
}

/// The signed crawl speed for an [`overshoot`]: ramped from zero at the band edge to
/// [`MAX_SPEED`] at [`RAMP`] px past it, then flat.
///
/// Linear rather than eased: the pointer's own distance is the ramp, and a curve on top of it makes
/// the first pixels of travel move so little that the drag feels stuck.
pub fn velocity(over: f32) -> f32 {
    if over == 0.0 {
        return 0.0;
    }
    let ramp = (over.abs() / RAMP).min(1.0);
    over.signum() * MAX_SPEED * ramp
}

/// One frame of drag autoscroll across `handles`, given where the pointer is.
///
/// Moves at most one scroller, the innermost that can still move: nested viewports all contain the
/// pointer, and moving more than one would scroll the content by their sum. "Innermost" is the
/// smallest viewport, which is the only ordering available without a tree — and it is the right one
/// for nested scrollers, which are contained by definition.
///
/// Returns whether a view moved, so the caller knows to re-send the pointer and let the selection
/// extend. `false` means the drag is inside every band, pinned at an end, or `dt` is unusable.
pub fn drag_autoscroll(handles: &[ScrollHandle], pointer: Point, dt: f32) -> bool {
    if !dt.is_finite() || dt <= 0.0 {
        return false;
    }
    let dt = dt.min(MAX_STEP_SECS);
    let candidate = handles
        .iter()
        .filter_map(|handle| {
            let view = handle.viewport_rect()?;
            let axis = handle.axis();
            let (pointer, start, extent) = along(axis, pointer, view);
            let speed = velocity(overshoot(pointer, start, extent));
            let offset = handle.offset.get();
            let can_move = if speed > 0.0 {
                offset < handle.max.get() - PINNED
            } else if speed < 0.0 {
                offset > PINNED
            } else {
                false
            };
            can_move.then_some((handle, view, speed))
        })
        .min_by(|a, b| area(a.1).total_cmp(&area(b.1)));
    let Some((handle, _, speed)) = candidate else {
        return false;
    };
    handle.scroll_by(speed * dt);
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

    #[test]
    fn the_band_holds_the_pointer_still() {
        // Middle of a 400 px viewport: no band is in reach.
        assert_eq!(overshoot(200.0, 100.0, 400.0), 0.0);
        // Exactly on the inner edge of each band is still inside.
        assert_eq!(overshoot(112.0, 100.0, 400.0), 0.0);
        assert_eq!(overshoot(488.0, 100.0, 400.0), 0.0);
    }

    #[test]
    fn entering_a_band_crawls_towards_that_end() {
        let back = overshoot(106.0, 100.0, 400.0);
        let forward = overshoot(494.0, 100.0, 400.0);
        assert!(back < 0.0, "near the lead edge must pull towards the start");
        assert!(forward > 0.0, "near the trail edge must pull towards the end");
        assert!(velocity(back) < 0.0);
        assert!(velocity(forward) > 0.0);
    }

    #[test]
    fn speed_ramps_and_then_flattens() {
        let still = velocity(0.0);
        let half = velocity(RAMP * 0.5);
        let full = velocity(RAMP);
        let past = velocity(RAMP * 8.0);
        assert_eq!(still, 0.0);
        // One pixel into the band is a crawl, not a stop: the ramp starts at the band edge.
        assert!(velocity(-1.0).abs() < MAX_SPEED / RAMP + 1e-3);
        assert!(velocity(-1.0) > -MAX_SPEED / RAMP - 1e-3);
        assert!((half - MAX_SPEED * 0.5).abs() < 1e-3);
        assert!((full - MAX_SPEED).abs() < 1e-3);
        assert_eq!(past, MAX_SPEED, "past the ramp the crawl is capped");
    }

    #[test]
    fn a_collapsed_viewport_crawls_from_its_centre() {
        // 20 px viewport, two 12 px bands: they cannot both fit, so the band collapses and either
        // side of the centre still moves.
        assert!(overshoot(104.0, 100.0, 20.0) < 0.0);
        assert!(overshoot(116.0, 100.0, 20.0) > 0.0);
        assert_eq!(overshoot(110.0, 100.0, 20.0), 0.0);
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
