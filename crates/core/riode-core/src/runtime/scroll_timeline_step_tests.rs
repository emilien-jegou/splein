// Responsibility: Proof that a box declaring `from=` + `timeline=` paints the pose its own crossing
// asks for — and that a box that has not moved asks for nothing.

use super::super::imports::{
    crossing, ChildSegment, ContainerDef, Element, ExitTargets, Key, Position, ScrollTimeline,
    Size, Sizing, TimelineRange, Transform,
};
use super::super::{Engine, FrameReport};

const VIEWPORT_H: f32 = 300.0;

fn boxed(key: &str, width: f32, height: f32, timeline: Option<ScrollTimeline>) -> ContainerDef {
    ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::from(key)),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(Sizing::of(Size::Fixed(width))),
        height: Some(Sizing::of(Size::Fixed(height))),
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        is_overlay: false,
        has_layer: false,
        scrollable: false,
        overscroll: 0.0,
        enter: None,
        exit: None,
        scroll_timeline: timeline,
        layout_id: None,
        layout_motion: None,
        isolate_children: false,
        disabled: false,
        selected: false,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        activation: Default::default(),
        cursor: None,
        accessibility: crate::a11y::Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: Vec::new(),
        axes: None,
    }
}

fn offsets(x: f32, y: f32) -> ExitTargets {
    ExitTargets {
        scale: None,
        opacity: None,
        x: Some(x),
        y: Some(y),
    }
}

/// A 400×300 root holding one keyed child that declares the timeline. The child's exact box is the
/// engine's business — every expectation below is derived from the rect the layout published, so a
/// change in fit behaviour cannot turn this into a magic number.
fn engine_with(from: ExitTargets, range: TimelineRange) -> Engine {
    let mut engine = Engine::headless(400, VIEWPORT_H as u32);
    let child = Element::new(boxed(
        "card",
        400.0,
        100.0,
        Some(ScrollTimeline::new(range, from)),
    ));
    let mut root = boxed("root", 400.0, VIEWPORT_H, None);
    root.child_segments = vec![ChildSegment::Static(vec![child])];
    engine.mount(Element::new(root));
    let FrameReport { .. } = engine.frame();
    engine
}

#[test]
#[ntest::timeout(30_000)]
fn the_declared_pose_is_scaled_by_what_is_left_of_the_crossing() {
    let engine = engine_with(offsets(20.0, 10.0), TimelineRange::FULL);
    // The slot, which layout gave and the pose does not move: 400×100 at the top of a 300-high
    // viewport, so three quarters of the crossing is behind the box.
    let rect = engine.nodes().flow_rect("card").expect("the card mounted");
    assert_eq!(
        (rect.y, rect.height),
        (0.0, 100.0),
        "the fixture box moved: {rect:?}"
    );
    let transform = engine.nodes().transform("card").expect("the card mounted");
    // The band is the whole crossing, so the fraction left of the pose is `1 - crossing`.
    let expected_x = 20.0 * (1.0 - crossing(rect.y, rect.height, VIEWPORT_H));
    let expected_y = 10.0 * (1.0 - crossing(rect.y, rect.height, VIEWPORT_H));
    assert!(
        (transform.tx - expected_x).abs() < 0.01,
        "tx = {} expected {}",
        transform.tx,
        expected_x
    );
    assert!(
        (transform.ty - expected_y).abs() < 0.01,
        "ty = {} expected {}",
        transform.ty,
        expected_y
    );
    // And it is a real displacement, not an identity that trivially matches.
    assert!(transform.tx.abs() > 1.0, "the pose did not move the box");
}

#[test]
#[ntest::timeout(30_000)]
fn a_band_the_box_has_already_left_holds_the_full_pose() {
    // `view entry` covers the first quarter of a 100-in-300 crossing. The child measures past that,
    // so the motion is over and the box sits at its own pose.
    let engine = engine_with(
        offsets(20.0, 10.0),
        TimelineRange::new(riode_grammar::timeline::parse("view entry").expect("parses")),
    );
    let rect = engine.nodes().flow_rect("card").expect("the card mounted");
    let progress = crossing(rect.y, rect.height, VIEWPORT_H);
    let entry_end = rect.height / (VIEWPORT_H + rect.height);
    assert!(
        progress > entry_end,
        "the fixture must sit past the band: {progress} vs {entry_end}"
    );
    let transform = engine.nodes().transform("card").expect("the card mounted");
    assert!(transform.tx.abs() < 0.01, "tx = {}", transform.tx);
    assert!(transform.ty.abs() < 0.01, "ty = {}", transform.ty);
}

#[test]
#[ntest::timeout(30_000)]
fn a_still_box_is_not_repainted() {
    let mut engine = engine_with(offsets(20.0, 10.0), TimelineRange::FULL);
    // Geometry can still be finding its size on the second frame; wait for it to settle, because
    // the claim under test is about *a box that has not moved*.
    engine.frame();
    let transform = engine.nodes().transform("card").expect("still mounted");
    let report = engine.frame();
    assert_eq!(
        engine.nodes().transform("card"),
        Some(transform),
        "the pose moved between two identical frames"
    );
    assert_eq!(
        report.stats.paint_passes, 0,
        "a still timeline asked for a repaint it does not need"
    );
}

#[test]
#[ntest::timeout(30_000)]
fn a_tree_without_a_timeline_is_never_displaced() {
    let mut engine = Engine::headless(400, VIEWPORT_H as u32);
    engine.mount(Element::new(boxed("plain", 400.0, VIEWPORT_H, None)));
    engine.frame();
    // Nothing declared a band, so the step returned before touching a slot.
    assert_eq!(
        engine.nodes().transform("plain"),
        Some(Transform::IDENTITY),
        "an undeclared box was displaced"
    );
}
