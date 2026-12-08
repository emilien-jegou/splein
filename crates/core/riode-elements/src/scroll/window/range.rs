// Responsibility: The pure window arithmetic — the index range a pixel rect covers, the open-axis
// ratchet, the span clamp, and which side of a span a range reached. No reactive types, so every rule
// here is testable without a runtime.

use super::super::tracks::ScrollTrack;
use super::Span;
use std::ops::Range;

/// Which end of a span a range reached.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// The low end: the top of a row window, the left of a column window.
    Start,
    /// The high end: the bottom of a row window, the right of a column window.
    End,
}

/// The indices a pixel rect covers on one axis, overscan included.
///
/// A hidden track contains no pixel, so it can never be the first visible one —
/// [`ScrollTrack::index_at`] guarantees that — but a run of hidden tracks can sit inside the window,
/// which is why the range is not "two lookups and a subtraction".
///
/// The rect may start left of zero: a coordinate space with dead space above its index 0 (the origin
/// a canvas states) puts the viewport at a negative local offset. The floor is dropped from the band
/// rather than from the low end alone, so the window covers exactly the pixels it is looking at —
/// clamping the start and then adding the full extent would mount a dead space's worth of extra
/// tracks at every scroll position near the canvas edge.
pub(super) fn index_range(
    track: &ScrollTrack,
    offset: f64,
    extent: f64,
    overscan: usize,
) -> Range<usize> {
    let start = offset.max(0.0);
    let end = (offset + extent.max(0.0)).max(start);
    let first = track.index_at(start).saturating_sub(overscan);
    let last = (track.index_at(end) + 1 + overscan).max(first);
    first..last
}

/// Clamps a range to its span. Only `end` trims it: a span that begins deep still has nothing above
/// its start, but the window may legitimately show the floor.
pub(super) fn clamp_range(range: Range<usize>, span: Span) -> Range<usize> {
    let end = match span.end {
        Some(end) => range.end.min(end),
        None => range.end,
    };
    range.start.min(end)..end
}

/// Which side of its span a range reached, if any. An open span has no high end, so only its floor can
/// be reached — and index 0 of a span that starts there is not an edge worth reporting.
pub(super) fn side_of(range: &Range<usize>, span: Span) -> Option<Side> {
    if span.start > 0 && range.start <= span.start {
        return Some(Side::Start);
    }
    match span.end {
        Some(end) if range.end >= end => Some(Side::End),
        _ => None,
    }
}

/// One frame's observation per axis: rows, then columns.
pub(super) type Sides = [Option<Side>; 2];

/// The crossings a frame produced, one slot per axis: `(axis, side)` when that axis fired.
pub(super) type Crossings = [Option<(usize, Side)>; 2];

/// The crossings between two frames of side observations, and the state to carry into the next.
///
/// One slot per axis: a diagonal pan reaches two edges in the same frame, and a single shared slot
/// reported only the second crossing while the first stayed latched, so that edge never fired again
/// until the window left the band. A side re-arms the axis only by going back to `None`.
pub(super) fn crossings(before: Sides, now: Sides) -> (Sides, Crossings) {
    let mut fired: Crossings = [None, None];
    for axis in 0..2 {
        if before[axis] != now[axis] {
            fired[axis] = now[axis].map(|side| (axis, side));
        }
    }
    (now, fired)
}

/// The extent an open axis must report so the user can keep going: never below two viewports, never
/// below what is already claimed, and stepped by whole quanta so the thumb does not creep.
///
/// `need` is the covered end plus the window's own lead band, in pixels. The result is monotone, which
/// is what stops the thumb from growing back when the user scrolls up.
pub(super) fn ratchet(current: f64, need: f64, viewport: f64, quantum: f64) -> f64 {
    let floor = current.max(viewport.max(1.0) * 2.0);
    if need <= floor {
        return floor;
    }
    let quantum = quantum.max(1.0);
    floor + ((need - floor) / quantum).ceil() * quantum
}

#[cfg(test)]
#[path = "range_tests.rs"]
mod range_tests;
