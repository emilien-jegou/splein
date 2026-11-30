// Responsibility: Drag autoscroll — how fast a scroller crawls while a selection drag is held past its edge.

//! A drag that leaves the viewport has to keep selecting, which means the viewport has to keep
//! moving: the browser's rule is that the band under the pointer grows even though the pointer is
//! standing still. That needs two things the engine already publishes separately — where the
//! pointer is (`Engine::pointer_position`) and which scrollers exist (`ScrollHandle`) — and one
//! policy that belongs to the client: how fast, and which scroller.
//!
//! The policy is §15.9 of `ui-ux-roadmap.md`: **saturation, not a ramp**, and it hands over a
//! *velocity* rather than a per-frame step, so the scroller's own motion object owns the smoothing.
//! Deliberately engine-free — the caller passes the pointer, the handles and a frame duration, so the
//! whole policy is testable with no window, no clock and no layout pass. The engine re-extending the
//! selection is the caller's second half: scroll, then re-send the pointer position, because a
//! selection only grows on a pointer move.

use riode_core::foundation::{Direction, Point, ResolvedRect};
use riode_elements::scroll::motion::AUTO_CAP;
use riode_elements::scroll::ScrollHandle;

/// The zone just inside a viewport edge that already crawls.
///
/// Browsers autoscroll before the pointer leaves the box, not only after: holding a drag a couple of
/// pixels from the edge is how a slow precise extension is done, and requiring an exit to the window
/// margin first would make it impossible.
pub const EDGE_BAND: f32 = 12.0;

/// The overshoot that reaches 63 % of the cap — `1 - e⁻¹`. Three of these is 95 %.
pub const RAMP: f32 = 40.0;

/// The nudge a pointer one pixel into the band still gets, so entering reads as a crawl and not as a
/// broken gesture.
pub const FLOOR: f32 = 20.0;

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

/// The signed crawl speed for an [`overshoot`] in a viewport of `viewport` px.
///
/// Saturating rather than linear: `v = cap·(1 − e^(−over/RAMP))` is C¹ at the band edge, so a pointer
/// drifting in does not step from zero to a fixed rate, and it flattens on its own instead of
/// hitting a ceiling. `RAMP` is exactly the distance that reaches 63 % of the cap.
///
/// The cap is a fraction of the viewport (`AUTO_CAP`), so a short and a tall window crawl at the same
/// *rate of reading* rather than at the same pixel speed.
pub fn velocity(over: f32, viewport: f32) -> f32 {
    if over == 0.0 {
        return 0.0;
    }
    let cap = AUTO_CAP * viewport.max(1.0);
    let ramp = cap * (1.0 - (-over.abs() / RAMP).exp());
    over.signum() * ramp.max(FLOOR.min(cap))
}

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
        let offset = handle.offset.get();
        let can_move = if speed > 0.0 {
            offset < handle.max.get() - PINNED
        } else if speed < 0.0 {
            offset > PINNED
        } else {
            false
        };
        if can_move && area(view) < smallest {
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

    /// §15.13, to the decimal: at V = 700 the cap is 630 px/s, so 8 px in is 18.13 %, 40 px is 63.21 %
    /// and 120 px is 95.02 %.
    #[test]
    fn the_crawl_saturates_instead_of_ramping() {
        let cap = AUTO_CAP * 700.0;
        assert!((cap - 630.0).abs() < 1e-3);
        assert!((velocity(8.0, 700.0) - 114.2).abs() < 0.1, "{}", velocity(8.0, 700.0));
        assert!((velocity(40.0, 700.0) - 398.2).abs() < 0.1);
        assert!((velocity(120.0, 700.0) - 598.6).abs() < 0.1);
        // Symmetric: the same distance past the leading edge pulls the other way.
        assert!((velocity(-40.0, 700.0) + 398.2).abs() < 0.1);
    }

    /// `RAMP` is defined as the 63 % point, so it has to keep being one: `1 - e⁻¹ = 0.63212`.
    #[test]
    fn ramp_is_the_63_percent_point() {
        let cap = AUTO_CAP * 700.0;
        assert!((velocity(RAMP, 700.0) / cap - 0.6321206).abs() < 1e-5);
    }

    /// A taller window crawls proportionally faster, so a screen of text takes the same time to
    /// cross whichever window it is in.
    #[test]
    fn the_cap_scales_with_the_viewport() {
        let ratio = velocity(40.0, 1400.0) / velocity(40.0, 700.0);
        assert!((ratio - 2.0).abs() < 1e-4, "ratio was {ratio}");
    }

    /// One pixel into the band still moves: below `FLOOR` the crawl would look broken, so it floors.
    #[test]
    fn entering_the_band_never_stalls() {
        assert_eq!(velocity(0.0, 700.0), 0.0);
        assert!(velocity(0.5, 700.0) >= FLOOR - 1e-3);
        assert!(velocity(0.5, 700.0) < FLOOR + 1e-3);
        // A viewport so short that the cap is below the floor is capped, never inverted.
        assert!(velocity(20.0, 10.0) <= AUTO_CAP * 10.0 + 1e-3);
    }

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
        assert!(velocity(back, 400.0) < 0.0);
        assert!(velocity(forward, 400.0) > 0.0);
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
