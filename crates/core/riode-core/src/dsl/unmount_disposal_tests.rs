// Single responsibility: Proof that unmounting a component releases the hook state it filed — the
// acceptance check for "unmounting reliably releases resources".

//! The failure this file exists for was structural, not incidental: hook state is filed in the
//! runtime under the *scope* a body ran in, while a removal is only observable at reconcile time, by
//! *node*. Nothing joined the two, so a component that left the tree kept its signals, its effects
//! and its call-site-keyed slots forever — and the one function written to dispose them had no way
//! to be reached.
//!
//! The join is now the node's own `owner_scope`, counted by the runtime: a scope is dropped when its
//! last retained node stops naming it. These tests assert the counts, not the presence of a call,
//! because "the purge calls the disposer" is a claim about code and "the count came back" is a claim
//! about state.

use super::imports::*;
use super::{component_scope_named, ChildSegment, GroupDef};
use crate::reactive::hooks::{use_signal, use_signal_keyed, Cx};
use std::cell::RefCell;
use std::rc::Rc;

/// A plain box, built by hand: this crate has no `view!` macro.
fn boxed(key: &'static str) -> GroupDef {
    let mut def = GroupDef {
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::from(key)),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(Sizing::of(Size::Fixed(80.0))),
        height: Some(Sizing::of(Size::Fixed(20.0))),
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        position: Position::Flow,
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
        reserve: false,
        disabled: false,
        selected: false,
        anchor: None,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        cursor: None,
        accessibility: Default::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: Vec::new(),
        axes: None,
    };
    def.width = Some(Sizing::of(Size::Fixed(80.0)));
    def
}

fn container(key: &'static str, children: Vec<Element>) -> Element {
    let mut def = boxed(key);
    def.width = Some(Sizing::of(Size::Fixed(200.0)));
    def.height = Some(Sizing::of(Size::Fixed(100.0)));
    def.child_segments = vec![ChildSegment::Static(children)];
    Element::new(def)
}

/// A component that allocates one ordinal hook slot and one call-site-keyed slot.
///
/// Two kinds on purpose: they live in different tables (`hook_states` and `keyed_hook_states`), and a
/// disposal path that walks only one of them is exactly the gap this file guards.
fn card(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
    let cx = Cx::new(Rc::clone(runtime));
    cx.enter_keyed(parent, || {
        component_scope_named("Card", "unmount_disposal_tests.rs", &[], || -> Element {
            let _ordinal = use_signal(0u32);
            let _keyed = use_signal_keyed("note", 0u32);
            Element::new(boxed("card"))
        })
    })
}

fn mounted(runtime: &Rc<RefCell<ReactiveRuntime>>, children: Vec<Element>) -> Engine {
    let mut engine = Engine::with_runtime(Rc::clone(runtime), container("root", children), 200, 100);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

#[test]
#[ntest::timeout(30_000)]
fn a_component_that_leaves_the_tree_takes_its_hook_state_with_it() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![card(&runtime, "page")]);
    assert!(
        engine.rect(Key::from("card")).is_some(),
        "the component mounted"
    );

    let state = runtime.borrow();
    let instances = state.hook_instance_count();
    let scopes = state.owned_scope_count();
    drop(state);
    assert_eq!(
        instances, 1,
        "one component instance is one entry in each hook table"
    );
    assert!(scopes >= 1, "the node names the scope that built it");

    // The `<if>` around it went false: the same root reconciles with one child fewer.
    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(engine.rect(Key::from("card")).is_none(), "the box left");

    let state = runtime.borrow();
    assert_eq!(
        state.hook_instance_count(),
        0,
        "an unmounted component files no hook state, ordinal or call-site-keyed"
    );
    assert_eq!(
        state.owned_scope_count(),
        0,
        "and no node still names the scope that filed it"
    );
}

#[test]
#[ntest::timeout(60_000)]
fn remounting_a_component_does_not_accumulate_state() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![card(&runtime, "page")]);
    let mounted_once = runtime.borrow().hook_instance_count();
    assert_eq!(mounted_once, 1);

    // Ten cycles: the count must come back every time, not drift upward by one.
    for cycle in 0..10 {
        engine.mount(container("root", Vec::new()));
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            0,
            "cycle {cycle} left the unmounted component's state behind"
        );
        engine.mount(container("root", vec![card(&runtime, "page")]));
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            mounted_once,
            "cycle {cycle} filed more than one instance's state"
        );
    }
}

#[test]
#[ntest::timeout(30_000)]
fn two_instances_of_one_component_are_two_owners() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(
        &runtime,
        vec![card(&runtime, "left"), card(&runtime, "right")],
    );
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        2,
        "same component type, different parents: two instances"
    );

    // Removing one of the two must not dispose the other: that is what counting nodes buys, and it
    // is why a scope is released per node rather than on the first removal.
    engine.mount(container("root", vec![card(&runtime, "right")]));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        1,
        "the survivor keeps its state"
    );

    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(runtime.borrow().hook_instance_count(), 0);
}

#[test]
#[ntest::timeout(30_000)]
fn a_keyed_row_releases_its_state_when_it_leaves_the_list() {
    /// One keyed list over the ids the test hands it — the shape a `for` over a signal builds.
    fn list(ids: Vec<u32>) -> Element {
        let rows = ChildSegment::keyed(
            ids,
            |id: &u32| *id,
            |_index, _id| {
                let _ordinal = use_signal(0u32);
                vec![ChildSegment::Static(vec![Element::new(boxed("row"))])]
            },
        );
        let mut def = boxed("list");
        def.child_segments = vec![rows];
        Element::new(def)
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![list(vec![1, 2, 3])]);
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        3,
        "three rows, three instances"
    );

    engine.mount(container("root", vec![list(vec![2])]));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        1,
        "the two rows that left released their state, and the survivor kept its own"
    );

    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        0,
        "the last row released its state too"
    );
}

/// The departure case, which is where "dispose on unmount" can be wrong rather than merely late.
///
/// A component that declares `use_exit` keeps painting itself out of the clock it filed, so its
/// state must survive its *logical* removal: the disposal point is the purge that follows the run,
/// not the reconcile that decided the removal. Disposing at the decision would leave the leaver
/// reading a dead signal, which is the one way this mechanism can be visibly wrong — and the reason
/// the contract is "the outlives-its-removal state is the departure, and nothing else".
#[test]
#[ntest::timeout(30_000)]
fn a_departing_component_keeps_its_state_until_its_run_lands() {
    fn leaving(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
        let cx = Cx::new(Rc::clone(runtime));
        cx.enter_keyed(parent, || {
            component_scope_named("Leaving", "unmount_disposal_tests.rs", &[], || -> Element {
                let exit = crate::dsl::presence::use_exit(crate::anim::Transition::ease(0.25));
                // A reader of the clock, so the run has something to advance for.
                let _painted = exit.progress();
                let _ordinal = use_signal(0u32);
                Element::new(boxed("card"))
            })
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![leaving(&runtime, "page")]);
    assert!(engine.rect(Key::from("card")).is_some(), "the card mounted");

    // The removal is decided here, and the departure is what keeps the card on screen.
    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("card")).is_some(),
        "a declared departure holds the box past its removal"
    );
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        1,
        "and its state is still its own while it paints out"
    );

    // Long enough for the quarter second to land at 60 Hz.
    for _ in 0..40 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("card")).is_none(),
        "the run lands and the box is purged"
    );
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        0,
        "the purge that follows the run is where the state goes"
    );
    assert_eq!(
        runtime.borrow().owned_scope_count(),
        0,
        "and the scope's owner record goes with it"
    );
}

/// The other half of "unmounting releases resources": the registrations a hook makes *outside* hook
/// memory.
///
/// A FLIP cell files two of them — a post-layout sample and a keepalive ticker — and both hold the
/// cell, which holds an element handle, which holds the runtime. That is a cycle: keeping either one
/// alive past the component keeps the whole session alive, which is why "the engine can be dropped"
/// and "the row released its state" are the same question asked twice.
#[test]
#[ntest::timeout(30_000)]
fn a_flip_cells_registrations_leave_with_its_component() {
    use crate::anim::Spring;
    use crate::dsl::use_layout;

    fn flipping(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
        let handle = crate::dsl::ElementRef::new(Rc::clone(runtime));
        let cx = Cx::new(Rc::clone(runtime));
        cx.enter_keyed(parent, || {
            component_scope_named("Flipping", "unmount_disposal_tests.rs", &[], || -> Element {
                let (_transform, _flip) = use_layout(handle.clone(), Spring::snappy());
                let mut def = boxed("card");
                def.element_ref = Some(handle.clone());
                Element::new(def)
            })
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let callbacks = runtime.borrow().post_layout_count();
    let tickers = runtime.borrow().ticker_count();

    let mut engine = mounted(&runtime, vec![flipping(&runtime, "page")]);
    assert!(engine.rect(Key::from("card")).is_some(), "the card mounted");
    assert!(
        runtime.borrow().post_layout_count() > callbacks,
        "the cell registered its sample"
    );
    assert!(
        runtime.borrow().ticker_count() > tickers,
        "and its keepalive ticker"
    );

    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();

    let state = runtime.borrow();
    assert_eq!(
        state.post_layout_count(),
        callbacks,
        "the sample left with the component, not with the session"
    );
    assert_eq!(
        state.ticker_count(),
        tickers,
        "and so did the clock that kept it asking for frames"
    );
}

/// The engine's own destructor, proven by reachability rather than by an empty incident list.
///
/// The graph is cyclic by construction — cells own handles, handles own the runtime, the runtime owns
/// the cells — so a session that does not cut its registrations at teardown never reclaims anything.
/// A `Weak` is the only assertion that can tell "dropped" from "leaked but quiet".
#[test]
#[ntest::timeout(30_000)]
fn a_session_that_used_motion_is_reclaimed_when_its_engine_goes() {
    use crate::anim::Spring;
    use crate::dsl::use_layout;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let weak = Rc::downgrade(&runtime);
    {
        let handle = crate::dsl::ElementRef::new(Rc::clone(&runtime));
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("page", || {
            component_scope_named("Flipping", "unmount_disposal_tests.rs", &[], || -> Element {
                let (_transform, _flip) = use_layout(handle.clone(), Spring::snappy());
                let mut def = boxed("card");
                def.element_ref = Some(handle.clone());
                Element::new(def)
            })
        });
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 100);
        for _ in 0..5 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }
    }
    // The engine is gone; the only handle left is this test's own.
    drop(runtime);
    assert!(
        weak.upgrade().is_none(),
        "a session with a live FLIP cell must still be reclaimable at teardown"
    );
}
