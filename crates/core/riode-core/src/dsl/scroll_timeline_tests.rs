// Responsibility: Proof that a scroll-driven timeline paints the pose its crossing asks for, and
// that a still box asks for nothing.

use super::super::imports::{ResolvedRect, Transform};
use super::ScrollTimeline;

/// A box 50 wide and `height` tall: narrow enough that a centre offset is an
/// exact number in an assertion.
fn box_of(height: f32) -> ResolvedRect {
    ResolvedRect {
        x: 0.0,
        y: 0.0,
        width: 50.0,
        height,
    }
}

fn timeline(from: &str, band: &str) -> ScrollTimeline {
    ScrollTimeline::parse(from, band).expect("the pair is a declaration")
}

fn pose_at(timeline: &mut ScrollTimeline, progress: f32) -> (Option<Transform>, bool) {
    match timeline
        .pose()
        .progress(progress)
        .rect(box_of(100.0))
        .viewport_h(300.0)
        .base_transform(Transform::IDENTITY)
        .call()
    {
        Some((_, transform)) => (Some(transform), true),
        None => (None, false),
    }
}

#[test]
fn the_offsets_are_what_is_left_of_the_declared_pose() {
    let mut animated = timeline("x 20 y -40", "view");
    let (transform, painted) = pose_at(&mut animated, 0.25);
    assert!(painted);
    let transform = transform.expect("a pose was produced");
    // A quarter across the crossing leaves three quarters of the declared offsets.
    assert!((transform.tx - 15.0).abs() < 1e-4, "tx = {}", transform.tx);
    assert!((transform.ty + 30.0).abs() < 1e-4, "ty = {}", transform.ty);
}

#[test]
fn the_far_end_of_the_band_is_the_boxs_own_pose() {
    let mut animated = timeline("x 20", "view");
    let (transform, _) = pose_at(&mut animated, 1.0);
    assert_eq!(transform, Some(Transform::IDENTITY));
}

#[test]
fn a_declared_transform_is_multiplied_not_replaced() {
    let mut animated = timeline("y 10", "view");
    let declared = Transform::from_translation(100.0, 0.0);
    let (_, transform) = animated
        .pose()
        .progress(0.5)
        .rect(box_of(100.0))
        .viewport_h(300.0)
        .base_transform(declared)
        .call()
        .expect("progress changed");
    // Half the declared offset on top of where the box already sits.
    assert!((transform.tx - 100.0).abs() < 1e-4, "tx = {}", transform.tx);
    assert!((transform.ty - 5.0).abs() < 1e-4, "ty = {}", transform.ty);
}

#[test]
fn a_still_box_asks_for_no_paint() {
    let mut animated = timeline("x 20", "view");
    assert!(pose_at(&mut animated, 0.5).1, "the first seek paints");
    assert!(
        !pose_at(&mut animated, 0.5).1,
        "the same fraction is no work"
    );
    assert!(
        pose_at(&mut animated, 0.6).1,
        "a moved fraction paints again"
    );
}

/// A base transform that changed under a stationary scroll position is a
/// different pose, so it is painted.
///
/// The cache used to key on the seek fraction alone, and the base is applied
/// only past the early return — so a reactive change to the declared transform
/// at a still offset waited for the reader to scroll. `a_still_box_asks_for_no_paint`
/// is the negative control: the *same* base at the same fraction is still no
/// work.
#[test]
fn a_changed_base_transform_repaints_at_a_still_fraction() {
    let mut animated = timeline("y 10", "view");
    let still = Transform::IDENTITY;
    let moved = Transform::from_translation(100.0, 0.0);
    assert!(
        animated
            .pose()
            .progress(0.5)
            .rect(box_of(100.0))
            .viewport_h(300.0)
            .base_transform(still)
            .call()
            .is_some(),
        "the first seek paints"
    );
    let repaint = animated
        .pose()
        .progress(0.5)
        .rect(box_of(100.0))
        .viewport_h(300.0)
        .base_transform(moved)
        .call()
        .expect("a changed base at a still fraction paints");
    assert!(
        (repaint.1.tx - 100.0).abs() < 1e-4,
        "the new base is in the pose: tx = {}",
        repaint.1.tx
    );
    assert!(
        animated
            .pose()
            .progress(0.5)
            .rect(box_of(100.0))
            .viewport_h(300.0)
            .base_transform(moved)
            .call()
            .is_none(),
        "the same base at the same fraction is no work"
    );
}

#[test]
fn capturing_the_base_forgets_the_last_fraction() {
    let mut animated = timeline("x 20", "view");
    assert!(pose_at(&mut animated, 0.5).1);
    // A rebuild reinstalls the declared paint, so the pose must be written over it again even
    // though the crossing has not moved.
    animated.capture(None);
    assert!(pose_at(&mut animated, 0.5).1);
}

#[test]
fn alpha_is_the_other_axis_and_only_when_declared() {
    assert!(
        timeline("opacity 0", "view")
            .pose()
            .progress(0.5)
            .rect(box_of(100.0))
            .viewport_h(300.0)
            .base_transform(Transform::IDENTITY)
            .call()
            .expect("first seek")
            .0
            .is_some(),
        "a declared opacity fades the composite"
    );
    assert!(
        timeline("x 20", "view")
            .pose()
            .progress(0.5)
            .rect(box_of(100.0))
            .viewport_h(300.0)
            .base_transform(Transform::IDENTITY)
            .call()
            .expect("first seek")
            .0
            .is_none(),
        "a motion with no opacity leaves the composite alone"
    );
}

#[test]
fn a_declared_scale_grows_the_box_about_its_own_centre() {
    let mut animated = timeline("scale 0.5", "view");
    let transform = animated
        .pose()
        .progress(0.0)
        .rect(box_of(100.0))
        .viewport_h(300.0)
        .base_transform(Transform::IDENTITY)
        .call()
        .expect("the first seek paints")
        .1;
    // Half size about the centre of a 50-wide box: the left edge moves in by a
    // quarter of the width, and nothing grows from the corner.
    assert!((transform.tx - 12.5).abs() < 1e-4, "tx = {}", transform.tx);
    assert!((transform.a - 0.5).abs() < 1e-4, "a = {}", transform.a);
    let landed = animated
        .pose()
        .progress(1.0)
        .rect(box_of(100.0))
        .viewport_h(300.0)
        .base_transform(Transform::IDENTITY)
        .call()
        .expect("the crossing moved")
        .1;
    assert_eq!(
        landed,
        Transform::IDENTITY,
        "the far end is the box's own size"
    );
}

#[test]
fn equality_is_the_declaration_not_what_the_engine_wrote() {
    let mut written = timeline("x 20", "view");
    let declared = timeline("x 20", "view");
    assert_eq!(written, declared);
    let _ = pose_at(&mut written, 0.5);
    assert_eq!(
        written, declared,
        "a painted timeline must still compare equal"
    );
    assert_ne!(written, timeline("x 21", "view"));
}

#[test]
fn the_parse_is_the_pair_or_nothing() {
    assert!(ScrollTimeline::parse("x 20", "view entry").is_some());
    assert!(
        ScrollTimeline::parse("ease 0.2 x 20", "view").is_none(),
        "no clock to time"
    );
    assert!(
        ScrollTimeline::parse("stagger 0.1 x 20", "view").is_none(),
        "nothing to stagger"
    );
    assert!(ScrollTimeline::parse("x 20", "view middle").is_none());
}

#[test]
fn the_band_is_honoured_rather_than_the_whole_crossing() {
    // `view entry` covers the first quarter of the crossing of a 100 px box in a 300 px viewport,
    // so a crossing of 0.125 is halfway through the motion.
    let mut animated = timeline("x 20", "view entry");
    let (transform, _) = pose_at(&mut animated, 0.125);
    let transform = transform.expect("a pose was produced");
    assert!((transform.tx - 10.0).abs() < 1e-4, "tx = {}", transform.tx);
}

#[test]
fn the_default_band_is_the_whole_crossing() {
    let mut animated = ScrollTimeline::new(
        crate::anim::scroll_range::TimelineRange::FULL,
        Default::default(),
    );
    let (transform, painted) = pose_at(&mut animated, 0.0);
    assert!(painted);
    // No axes declared: nothing to displace, and the box sits where it was.
    assert_eq!(transform, Some(Transform::IDENTITY));
}
