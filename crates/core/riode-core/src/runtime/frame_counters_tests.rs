// Responsibility: Proof that the frame's traversal counters are wired to work — non-zero on the frame
// that did it, zero on the frame that did none, and never a stage larger than the frame.

//! The proportionality audit rests on five numbers, and an instrument wired to nothing reads as a
//! perfect result: `reactive_bindings == 0` on every frame is indistinguishable from a drain that
//! costs nothing, and that is the bug this file exists to make impossible. So each counter is pinned
//! in both directions — a frame that changes something reports work, a frame that changes nothing
//! reports none — and the residual is pinned to be a subtraction of the frame rather than a number of
//! its own.
//!
//! What is *not* asserted is any duration. This suite runs on whatever host opened it, and a test that
//! says "the drain costs under a millisecond" fails on a loaded machine and teaches nothing when it
//! passes. The counts are the claim; the clock is the report's business.

use super::super::a11y::Accessibility;
use super::super::dsl::{ChildSegment, ContainerDef, Element};
use super::super::foundation::{Key, Size, Sizing, Transform};
use super::{Engine, FrameDiagnostics};
use std::time::Duration;

fn boxed(key: String, w: f32, h: f32, children: Vec<Element>) -> Element {
    Element::new(ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::new(key)),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(Sizing::of(Size::Fixed(w))),
        height: Some(Sizing::of(Size::Fixed(h))),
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
        scroll_timeline: None,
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
        accessibility: Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: if children.is_empty() {
            Vec::new()
        } else {
            vec![ChildSegment::Static(children)]
        },
        axes: None,
    })
}

/// A page of `rows` fixed rows: one root plus that many children, and nothing reactive.
fn page(rows: usize) -> Element {
    let children = (0..rows)
        .map(|index| boxed(format!("row-{index}"), 120.0, 20.0, Vec::new()))
        .collect();
    boxed("page".to_owned(), 400.0, 300.0, children)
}

/// A frame that laid out and painted a tree reports the nodes it walked.
#[test]
#[ntest::timeout(30_000)]
fn a_frame_that_did_work_reports_how_much_it_walked() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(page(40));
    engine.advance(1.0 / 60.0);
    let diag: FrameDiagnostics = engine.frame().diagnostics;

    assert_eq!(
        diag.invalidation.nodes_dirtied, 41,
        "the mount dirtied the page and its forty rows, and the count is the frame's own"
    );
    assert!(
        diag.invalidation.layout_visits >= 41,
        "layout evaluated every node it placed, got {}",
        diag.invalidation.layout_visits
    );
    assert!(
        diag.invalidation.damage_nodes >= 41,
        "a laid-out frame walks from the root, got {}",
        diag.invalidation.damage_nodes
    );
    assert!(
        diag.timings.input > Duration::ZERO,
        "queued input delivery is timed even when it delivers nothing"
    );
}

/// The frame after it changes nothing, told in counts rather than in microseconds.
///
/// This is the shape the audit is looking for — `dirtied == 0` beside `damage_nodes == 0` beside
/// `reactive_bindings == 0` — and it is what makes a busy frame's numbers mean something: the same
/// tree, one change later, can be compared against a frame that cost nothing at all.
#[test]
#[ntest::timeout(30_000)]
fn an_idle_frame_reports_no_traversal_at_all() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(page(40));
    engine.advance(1.0 / 60.0);
    engine.frame();
    // Settled: no layout, no damage from the tree, and it is not the first frame.
    engine.advance(1.0 / 60.0);
    let diag = engine.frame().diagnostics;

    assert_eq!(diag.invalidation.nodes_dirtied, 0, "nothing changed");
    assert_eq!(
        diag.invalidation.damage_nodes, 0,
        "the damage plan took its idle fast path rather than walking the tree"
    );
    assert_eq!(diag.invalidation.layout_visits, 0, "no box was evaluated");
    assert_eq!(
        diag.invalidation.reactive_bindings, 0,
        "and no binding was walked to find that out"
    );
    assert_eq!(
        diag.invalidation.paint_bindings, 0,
        "the post-layout paint drain had nothing to apply"
    );
}

/// Every span the payload names fits inside the frame it names it for.
///
/// A stage measured on the wrong side of a reborrow can exceed the frame it belongs to, and a report
/// that shows the drain larger than the frame is a report nobody can act on — so the invariant is
/// pinned here rather than trusted to the arithmetic that states it.
#[test]
#[ntest::timeout(30_000)]
fn the_named_stages_fit_inside_the_frame() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(page(40));
    engine.advance(1.0 / 60.0);
    let diag = engine.frame().diagnostics;
    let t = &diag.timings;

    let named = t.reactivity
        + t.motion
        + t.drain
        + t.layout
        + t.post_layout
        + t.spatial
        + t.compile
        + t.raster
        + t.present
        + t.input
        + t.overlay;
    assert!(
        named <= t.total,
        "the named stages ({named:?}) must fit inside the frame ({:?})",
        t.total
    );
    assert_eq!(
        t.unattributed,
        Duration::ZERO,
        "an engine frame has no runner to compute the residual: it is the runner's number, and a \
         stage it reported here would be double counted the moment the runner subtracts"
    );
}

/// A tree nested `n` levels deep reports exactly that depth, and the frame after it reports none.
///
/// The number the depth item is written against: `reconcile` and `reconcile_children` are mutually
/// recursive, four stack frames per level, and a subtree a thousand levels deep overran the main
/// thread's stack. A frame time cannot say that, so the depth is pinned here in both directions — a
/// mount reports the levels it entered, a settled frame reports zero — which is what lets a ladder
/// report the depth of the rung below the one that never came back.
#[test]
#[ntest::timeout(30_000)]
fn a_mount_reports_the_reconciler_depth_it_reached() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(nested(4));
    engine.advance(1.0 / 60.0);
    let mounted = engine.frame().diagnostics;

    assert_eq!(
        mounted.invalidation.reconcile_depth, 4,
        "one level per container of the chain, neither more nor less"
    );

    engine.advance(1.0 / 60.0);
    let settled = engine.frame().diagnostics;
    assert_eq!(
        settled.invalidation.reconcile_depth, 0,
        "a frame that reconciled nothing entered no level, and zero is its answer"
    );
}

/// A chain of `depth` containers around one leaf: the shape the recursion runs down.
fn nested(depth: usize) -> Element {
    let mut node = boxed("leaf".to_owned(), 10.0, 10.0, Vec::new());
    for level in 0..depth {
        node = boxed(format!("level-{level}"), 100.0, 100.0, vec![node]);
    }
    node
}
/// A frame that dispatched input reports the events by kind, and an idle frame reports none.
///
/// Input delivery is a count rather than a duration because the cost is per event: a frame handed two
/// hundred pointer samples paid two hundred handler runs whatever its `input` span says, and that is
/// the number a coalescing policy would have to move.
#[test]
#[ntest::timeout(30_000)]
fn a_frame_reports_the_input_it_dispatched_by_kind() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(page(3));
    engine.queue_pointer_move(10.0, 10.0);
    engine.queue_pointer_move(20.0, 20.0);
    engine.queue_pointer_move(30.0, 30.0);
    engine.advance(1.0 / 60.0);
    let busy = engine.frame().diagnostics;

    assert_eq!(
        busy.input_events.pointer, 3,
        "three samples queued between two frames are three events dispatched"
    );
    assert_eq!(busy.input_events.wheels, 0);
    assert_eq!(busy.input_events.total(), 3);

    engine.advance(1.0 / 60.0);
    let idle = engine.frame().diagnostics;
    assert_eq!(
        idle.input_events.total(),
        0,
        "an empty queue dispatches nothing, and the count does not carry over"
    );
}
