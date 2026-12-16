// Responsibility: Proof that a rebuild which restates its declarations marks nothing, and that one
// which changes a value marks the node that changed.

//! A group is rebuilt from a fresh `Element` on every frame it appears in, and on a page of rows that
//! rebuilt group almost always says exactly what it said a frame ago. The mark that a reconcile owes
//! is therefore a *difference*, not a call, and the difference is what these two tests pin: the same
//! segment rebuilt twice dirties nothing and lays nothing out, and the same segment with one row
//! moved by a point dirties that row and no other.
//!
//! Both assertions are counters, not durations — `nodes_dirtied` and `layout_visits` are what the
//! frame reports about itself, so a host under load changes nothing here.

use super::imports::{
    Accessibility, ChildSegment, Element, Engine, Key, Readable, Signal, Size, Sizing, Transform,
};
use super::ContainerDef;
use std::cell::Cell;
use std::rc::Rc;

/// A fixed box with a key: the smallest element a rebuild can restate.
fn cell(key: String, height: f32) -> Element {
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
        width: Some(Sizing::of(Size::Fixed(120.0))),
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
        child_segments: Vec::new(),
        axes: None,
    })
}

/// A page whose row list is rebuilt by the scheduler, under a signal the caller can write.
///
/// The list is dynamic on purpose: a rebuild is what a `ChildSegment::Dynamic` re-flatten *is*, and
/// the segment's read is what gives the parent a measure subscriber at all. The same segment is in
/// `bindings.children` as well as `child_segments`, and that is the pair the drain needs: the first
/// is what the scheduler rebuilds from when the read is invalidated, the second is what a mount
/// flattens. One without the other is a list that renders once and never again.
fn page(tick: Signal<u32>, rows: usize, builds: Rc<Cell<u32>>) -> Element {
    let segment = ChildSegment::Dynamic(Rc::new(move || {
        builds.set(builds.get() + 1);
        let step = tick.get();
        (0..rows)
            .map(|index| {
                // One row moves, and only when the tick is odd: the second test's change, and the
                // first test's no-op.
                let moved = index == 3 && step % 2 == 1;
                cell(
                    format!("row-{index}"),
                    if moved { 21.0 } else { 20.0 },
                )
            })
            .collect()
    }));
    Element::new(ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::new("page".to_owned())),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(Sizing::of(Size::Fixed(400.0))),
        height: Some(Sizing::of(Size::Fixed(300.0))),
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
        bindings: crate::tree::binding::DynamicBindings {
            children: Some(vec![segment.clone()]),
            ..Default::default()
        },
        child_segments: vec![segment],
        axes: None,
    })
}

const ROWS: usize = 8;

/// A segment rebuilt with the same values marks nothing and lays nothing out.
#[test]
#[ntest::timeout(30_000)]
fn a_rebuild_that_restates_itself_marks_nothing() {
    let mut engine = Engine::headless(400, 300);
    let tick = engine.signal(0u32);
    let builds = Rc::new(Cell::new(0u32));
    engine.mount(page(tick, ROWS, Rc::clone(&builds)));
    engine.advance(1.0 / 60.0);
    let mount = engine.frame().diagnostics;
    assert_eq!(
        mount.invalidation.nodes_dirtied,
        ROWS + 1,
        "the mount dirtied the page and its rows"
    );
    engine.advance(1.0 / 60.0);
    engine.frame();

    // An even tick leaves every row exactly as it was: the segment re-runs, all eight rows are
    // reconciled again, and not one of them has anything to report.
    tick.set(2);
    engine.advance(1.0 / 60.0);
    let diag = engine.frame().diagnostics;
    assert!(
        builds.get() >= 2,
        "the segment re-ran, so the rows really were rebuilt: {} builds",
        builds.get()
    );

    assert_eq!(
        diag.invalidation.nodes_dirtied, 0,
        "eight identical rows rebuilt, and the tree marked nothing"
    );
    assert_eq!(
        diag.invalidation.layout_visits, 0,
        "nothing moved, so no box was evaluated"
    );
    assert_eq!(
        diag.invalidation.damage_nodes, 0,
        "no node was damaged by a rebuild that changed nothing"
    );
}

/// One row that moves by a point is a rebuild that marked, and the page re-solves.
///
/// The other half of the same claim, and the one that would make the test above pass for the wrong
/// reason: a witness that answered "no" to everything would be a frozen page. The node this frame
/// reports is the page — a mark made inside the drain lands on the node's flags the same frame and in
/// the frame's dirty set the next one — so the claim here is the pair: the rebuild marked, and layout
/// ran because of it.
#[test]
#[ntest::timeout(30_000)]
fn a_rebuild_that_moves_a_row_marks() {
    let mut engine = Engine::headless(400, 300);
    let tick = engine.signal(0u32);
    let builds = Rc::new(Cell::new(0u32));
    engine.mount(page(tick, ROWS, Rc::clone(&builds)));
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();

    let before = builds.get();
    tick.set(1);
    engine.advance(1.0 / 60.0);
    let diag = engine.frame().diagnostics;
    assert!(
        builds.get() > before,
        "the segment re-ran, so the rows really were rebuilt: {} -> {}",
        before,
        builds.get()
    );

    assert_eq!(
        diag.invalidation.nodes_dirtied, 1,
        "the page, because the row list it rebuilt marked; the restated case marks nothing at all"
    );
    assert!(
        diag.invalidation.layout_visits > 0,
        "a row that grew re-solves the column it sits in"
    );
}
