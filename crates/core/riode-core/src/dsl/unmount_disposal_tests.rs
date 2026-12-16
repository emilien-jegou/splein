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

use super::super::reactive::hooks::{use_signal, use_signal_keyed, Cx};
use super::imports::*;
use super::{component_scope_named, ChildSegment, ContainerDef};
use std::cell::RefCell;
use std::rc::Rc;

/// A plain box, built by hand: this crate has no `view!` macro.
///
/// Shared with `departure_and_motion_tests`, which builds the same shape: two files' worth of
/// fixtures would be two chances for one of them to drift from what the crate really builds.
pub(super) fn boxed(key: &'static str) -> ContainerDef {
    let mut def = ContainerDef {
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
        width: Some(Sizing::of(Size::Fixed(80.0))),
        height: Some(Sizing::of(Size::Fixed(20.0))),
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

pub(super) fn container(key: &'static str, children: Vec<Element>) -> Element {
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
        component_scope_named()
            .path("Card")
            .source_file("unmount_disposal_tests.rs")
            .manifest(&[])
            .body(|| -> Element {
                let _ordinal = use_signal(0u32);
                let _keyed = use_signal_keyed("note", 0u32);
                Element::new(boxed("card"))
            })
            .call()
    })
}

pub(super) fn mounted(runtime: &Rc<RefCell<ReactiveRuntime>>, children: Vec<Element>) -> Engine {
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(runtime))
        .root(container("root", children))
        .width(200)
        .height(100)
        .call();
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

/// A component whose hooks are *all* keyed files nothing in the ordinal table, so discovering the
/// scopes to release through that table alone missed it entirely: the slots survived the unmount and
/// a later remount recalled state from an instance that had already left the tree. The sweep now
/// walks the union of both registries.
#[test]
#[ntest::timeout(30_000)]
fn a_component_with_only_keyed_hooks_releases_them_too() {
    fn keyed_card(runtime: &Rc<RefCell<ReactiveRuntime>>, parent: &'static str) -> Element {
        let cx = Cx::new(Rc::clone(runtime));
        cx.enter_keyed(parent, || {
            component_scope_named()
                .path("Keyed")
                .source_file("unmount_disposal_tests.rs")
                .manifest(&[])
                .body(|| -> Element {
                    let _only = use_signal_keyed("only", 0u32);
                    Element::new(boxed("card"))
                })
                .call()
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = mounted(&runtime, vec![keyed_card(&runtime, "page")]);
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        1,
        "the keyed-only component filed its state"
    );

    engine.mount(container("root", Vec::new()));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        0,
        "a component with no ordinal hook had no entry in `hook_states`, so it was never swept"
    );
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

/// One component nested in another, reconciled as the same tree again.
///
/// Two scopes name one node here — the body's, then the boundary's — so a node's owner moves from a
/// scope to one inside it and straight back. Read as an unmount, that hand-over dropped the nested
/// component's hook state while its body's signals were still what the retained props read: on a hot
/// reload the sweep then released those signals, and the next frame panicked on the handles
/// (`stale SignalId: slot 3 is at generation 1, handle names 0`). The count says whether the state
/// survived, and reading the nested component's own signal says it is the *same* signal.
#[test]
#[ntest::timeout(30_000)]
fn a_nested_component_keeps_its_state_when_its_parent_reconciles() {
    fn page(
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        held: &Rc<RefCell<Option<Signal<u32>>>>,
    ) -> Element {
        let cx = Cx::new(Rc::clone(runtime));
        let held = Rc::clone(held);
        cx.enter_keyed("page", move || {
            component_scope_named()
                .path("Outer")
                .source_file("unmount_disposal_tests.rs")
                .manifest(&[])
                .body(move || -> Element {
                    let _outer = use_signal(0u32);
                    let inner_held = Rc::clone(&held);
                    component_scope_named()
                        .path("Inner")
                        .source_file("unmount_disposal_tests.rs")
                        .manifest(&[])
                        .body(move || -> Element {
                            let noted = use_signal(0u32);
                            inner_held.borrow_mut().replace(noted);
                            Element::new(boxed("inner"))
                        })
                        .call()
                })
                .call()
        })
    }

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let held: Rc<RefCell<Option<Signal<u32>>>> = Rc::new(RefCell::new(None));
    let mut engine = mounted(&runtime, vec![page(&runtime, &held)]);
    assert_eq!(
        runtime.borrow().hook_instance_count(),
        2,
        "the outer component and the one nested in it both filed state"
    );
    {
        let handle = held.borrow();
        handle.as_ref().expect("the nested body filed").set(7);
    }

    engine.mount(container("root", vec![page(&runtime, &held)]));
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        runtime.borrow().hook_instance_count(),
        2,
        "a nested component handed its node back to the boundary above it kept its state"
    );
    assert_eq!(
        held.borrow().as_ref().expect("still filed").get(),
        7,
        "and the signal it filed is still the one its props read"
    );
}
