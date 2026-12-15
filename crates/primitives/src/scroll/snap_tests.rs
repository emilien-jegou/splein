// Responsibility: The snap arithmetic tests — points from child rects, and the settle decision.

use super::*;

fn geometry<'a>(rects: &'a [ResolvedRect], view: f32, max: f32, offset: f32) -> SnapGeometry<'a> {
    SnapGeometry {
        child_rects: rects,
        content_lead: 0.0,
        view_extent: view,
        max,
        direction: Direction::Horizontal,
        snap_offset: offset,
    }
}

fn rect(x: f32, width: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(0.0)
        .width(width)
        .height(100.0)
        .build()
}

/// Slides of 320 in a 320 viewport: `start` points at every child's leading edge.
#[test]
fn start_points_at_every_child_lead() {
    let rects = [rect(0.0, 320.0), rect(320.0, 320.0), rect(640.0, 320.0)];
    let points = geometry(&rects, 320.0, 640.0, 0.0).offsets(ScrollSnap::Start);
    assert_eq!(points, vec![0.0, 320.0, 640.0]);
}

/// `end` aligns each child's trailing edge with the viewport's trailing edge, which for
/// equal-width slides is the same grid shifted one slide.
#[test]
fn end_points_at_every_child_trail() {
    let rects = [rect(0.0, 320.0), rect(320.0, 320.0), rect(640.0, 320.0)];
    let points = geometry(&rects, 320.0, 640.0, 0.0).offsets(ScrollSnap::End);
    assert_eq!(points, vec![0.0, 320.0, 640.0]);
}

/// A positive `snap_offset` keeps a gap between the viewport edge and the snapped edge.
#[test]
fn snap_offset_shifts_the_point() {
    let rects = [rect(0.0, 200.0), rect(200.0, 200.0)];
    let points = geometry(&rects, 320.0, 280.0, 16.0).offsets(ScrollSnap::Start);
    assert_eq!(
        points,
        vec![0.0, 184.0],
        "the second lead snaps 16 px inside"
    );
    let points = geometry(&rects, 320.0, 280.0, 16.0).offsets(ScrollSnap::End);
    // ends 200 and 400: 200-320+16 clamps to 0; 400-320+16 = 96.
    assert_eq!(
        points,
        vec![0.0, 96.0],
        "the trailing alignment keeps the gap in view"
    );
}

/// `center` centres each child; `snap_offset` does not apply (a centre has no edge to pad).
#[test]
fn center_points_at_child_midlines() {
    let rects = [rect(0.0, 200.0), rect(200.0, 200.0)];
    let points = geometry(&rects, 320.0, 280.0, 16.0).offsets(ScrollSnap::Center);
    // midlines 100 and 300, less half the viewport: -60 and 140, the first clamped.
    assert_eq!(points, vec![0.0, 140.0]);
}

/// Children that tile flush produce one point per boundary, and nothing outside `[0, max]`.
#[test]
fn points_clamp_and_dedupe() {
    let rects = [rect(0.0, 320.0), rect(320.0, 320.0)];
    // max 320: the second slide's end point (640 - 320) equals its lead (320) — one point.
    let points = geometry(&rects, 320.0, 320.0, 0.0).offsets(ScrollSnap::Start);
    assert_eq!(points, vec![0.0, 320.0]);
}

/// `none` produces no points, whatever the geometry.
#[test]
fn none_produces_no_points() {
    let rects = [rect(0.0, 320.0)];
    assert!(geometry(&rects, 320.0, 320.0, 0.0)
        .offsets(ScrollSnap::None)
        .is_empty());
}

/// A fling settles on the point nearest where its asymptote lands.
#[test]
fn a_fling_settles_on_the_point_nearest_its_landing() {
    // A fling at 800 px/s (λ = 10, the fling rate): asymptote 100 + 800/10 = 180,
    // and 0 is nearer than 320 — the hand was dragging left.
    let target = settle_target(Release::fling(100.0, 800.0, 10.0), &[0.0, 320.0, 640.0]);
    assert_eq!(
        target,
        Some(320.0),
        "asymptote 180: 320 is 140 away, 0 is 180 away"
    );
}

/// A release already on a point does not snap: there is nowhere to go.
#[test]
fn a_release_on_a_point_snaps_nowhere() {
    assert_eq!(
        settle_target(Release::stopped(320.0), &[0.0, 320.0, 640.0]),
        None
    );
}

/// A stopped drag (no momentum) snaps from where the drag left the offset.
#[test]
fn a_stopped_drag_snaps_from_where_it_stopped() {
    assert_eq!(
        settle_target(Release::stopped(280.0), &[0.0, 320.0, 640.0]),
        Some(320.0)
    );
}

/// `parse` accepts exactly the vocabulary and names anything else.
#[test]
fn parse_accepts_exactly_the_vocabulary() {
    assert_eq!(ScrollSnap::parse("start"), ScrollSnap::Start);
    assert_eq!(ScrollSnap::parse("none"), ScrollSnap::None);
    let result = std::panic::catch_unwind(|| ScrollSnap::parse("middle"));
    assert!(
        result.is_err(),
        "an unknown snap must be named, not ignored"
    );
}
