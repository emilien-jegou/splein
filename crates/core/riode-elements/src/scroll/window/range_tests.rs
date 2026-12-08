// Responsibility: Proves the window arithmetic — the index range, the span clamp, the edge rule, and
// the ratchet. Pure functions, no runtime.

use super::super::*;
use super::*;
use super::super::units::wire_eaten;

#[test]
fn a_uniform_axis_covers_the_rect_it_spans() {
    let track = ScrollTrack::uniform(32.0);
    // 712 px of viewport at offset 0 covers rows 0..=22, plus one, no overscan.
    assert_eq!(index_range(&track, 0.0, 712.0, 0), 0..23);
    // Offset 320 starts at row 10.
    assert_eq!(index_range(&track, 320.0, 320.0, 0), 10..21);
}

#[test]
fn overscan_widens_both_ends_and_never_goes_negative() {
    let track = ScrollTrack::uniform(10.0);
    assert_eq!(index_range(&track, 0.0, 50.0, 2), 0..8);
    assert_eq!(index_range(&track, 100.0, 50.0, 2), 8..18);
}

#[test]
fn hidden_tracks_are_skipped_by_the_window_not_just_by_the_lookup() {
    let track = ScrollTrack::uniform(10.0);
    track.hide(5);
    // Rows 0..=9 minus row 5: row 5's pixel band belongs to row 6, so the range still walks 6, 7, …
    let range = index_range(&track, 0.0, 100.0, 0);
    assert!(range.contains(&6) && range.contains(&4));
}

#[test]
fn a_band_left_of_zero_covers_only_the_pixels_it_has() {
    let track = ScrollTrack::uniform(10.0);
    // A viewport straddling the origin: 40 px of dead space, then 60 px of track. The band is
    // [0, 20), so the window walks three tracks — the two it covers and the one its end lands in —
    // not the eleven a full extent measured from a clamped start would reach.
    assert_eq!(index_range(&track, -40.0, 60.0, 0), 0..3);
}

#[test]
fn a_bounded_span_trims_the_end_but_not_the_floor() {
    let span = Span::bounded(20);
    assert_eq!(clamp_range(18..25, span), 18..20);
    assert_eq!(clamp_range(0..5, span), 0..5);
    let deep = Span {
        start: 100,
        end: Some(110),
    };
    assert_eq!(clamp_range(98..104, deep), 98..104);
}

#[test]
fn an_edge_is_reported_once_its_side_is_reached() {
    let span = Span::bounded(20);
    assert_eq!(side_of(&(0..18), span), None);
    assert_eq!(side_of(&(2..20), span), Some(Side::End));
    let deep = Span {
        start: 100,
        end: None,
    };
    assert_eq!(side_of(&(100..104), deep), Some(Side::Start));
    // An open span has no high end to reach.
    assert_eq!(side_of(&(400..404), deep), None);
}

#[test]
fn the_ratchet_grows_in_whole_quanta_and_never_shrinks() {
    // Below the floor: two viewports, whatever the claim.
    assert_eq!(ratchet(0.0, 100.0, 400.0, 400.0), 800.0);
    // A need past the floor grows by whole quanta, not by the shortfall.
    assert_eq!(ratchet(800.0, 900.0, 400.0, 400.0), 1200.0);
    // Already claimed more than needed: the claim holds, so the thumb cannot grow back.
    assert_eq!(ratchet(2400.0, 900.0, 400.0, 400.0), 2400.0);
}

#[test]
fn a_diagonal_pan_reports_both_edges_in_the_same_frame() {
    let (state, fired) = crossings([None, None], [Some(Side::End), Some(Side::End)]);
    assert_eq!(state, [Some(Side::End), Some(Side::End)]);
    assert_eq!(fired, [Some((0, Side::End)), Some((1, Side::End))]);
}

#[test]
fn a_latched_edge_does_not_fire_every_frame() {
    // Still in the band: the arm holds, so a handler that appends a page fires once.
    let (_, fired) = crossings([Some(Side::End), None], [Some(Side::End), None]);
    assert_eq!(fired, [None, None]);
    // Back out of the band re-arms it, and the next crossing is a new event.
    let (state, fired) = crossings([Some(Side::End), None], [None, None]);
    assert_eq!((state, fired), ([None, None], [None, None]));
    let (_, fired) = crossings([None, None], [Some(Side::End), None]);
    assert_eq!(fired, [Some((0, Side::End)), None]);
}

#[test]
fn each_axis_keeps_its_own_arm() {
    // Rows leave the band while columns stay latched: the column arm must survive.
    let (state, fired) = crossings([Some(Side::End), Some(Side::End)], [None, Some(Side::End)]);
    assert_eq!(state, [None, Some(Side::End)]);
    assert_eq!(fired, [None, None]);
    // And the row edge fires again once it comes back, without the column re-firing.
    let (_, fired) = crossings([None, Some(Side::End)], [Some(Side::End), Some(Side::End)]);
    assert_eq!(fired, [Some((0, Side::End)), None]);
}

/// The silent failure this exists for: a sized wrapper becomes the box the viewport measures, so a
/// claim above the measured height is a claim that never arrived.
#[test]
fn a_claim_the_viewport_did_not_measure_is_reported() {
    // 100 000 rows at 20 px claimed; the viewport measured 480 px of a 400 px pane.
    assert!(wire_eaten(2_000_000.0, 80.0, 400.0));
    // The same claim, measured: `max` is everything past the pane and the claim agrees with it.
    assert!(!wire_eaten(2_000_000.0, 1_999_600.0, 400.0));
    // Sub-pixel rounding at the far end of a long track is not a wrapper.
    assert!(!wire_eaten(2_000_000.0, 1_999_599.5, 400.0));
    // Nothing scrolls: the measured height is not recoverable, so nothing is claimed either way.
    assert!(!wire_eaten(2_000_000.0, 0.0, 400.0));
}
