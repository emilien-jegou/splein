// Responsibility: Proof that an instance's axes are addressable from outside its header — a `ref`
// carries the interface, a sibling reads it, and a body republishes another instance's axis.

//! Axes were readable only by the header that declared them: two `Input`s in one body had two
//! `focused` axes and no sibling could read either, so a form that asks "are both valid" could not
//! be built. The address is `ref={handle}`, which already carried geometry and events; it now
//! carries the instance's store as well, resolved when the element binds.
//!
//! Two facts are pinned here. A prop can be derived from *two* children's axes with no signal of the
//! caller's own — and stays live, because a write fans out to every node whose props read the store.
//! And a body can publish a name it does not own (`expose!(hovered = row.axis::<bool>("hovered"))`),
//! so one declared interface can mix origins without any inner element needing a group of its own.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Sizing;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::tree::NodeId;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// A field that publishes one name, from state it keeps: the caller sees `valid` and never
    /// learns there is a signal behind it.
    #[axes]
    pub struct FieldAxes {
        valid: bool,
    }

    #[component]
    fn Field(#[axe(group)] axes: FieldAxes, w: f32) -> impl IntoElement {
        let typed = use_signal(0usize);
        let valid = use_signal(false);
        expose!(valid = valid);
        let bump = (typed, valid);
        view! {
            <g
                @=axes
                w={w}
                h=20.0
                fill=0x333333
                on:click={move |_: &riode_core::input::ClickInfo| {
                    let typed = bump.0;
                    let valid = bump.1;
                    let n = typed.get() + 1;
                    typed.set(n);
                    valid.set(n >= 2);
                }}
            />
        }
    }

    /// Configured entirely from its two children: no signal, no callback, no handle of its own.
    #[component]
    pub fn Form() -> impl IntoElement {
        let first = use_ref();
        let second = use_ref();
        let a = first.clone();
        let b = second.clone();
        view! {
            <col w=200.0 h=200.0>
                <Field ref={first} w=40.0 />
                <Field ref={second} w=40.0 />
                <g
                    w={move || {
                        let both = a.axis::<bool>("valid").is_set() && b.axis::<bool>("valid").is_set();
                        Into::<Sizing>::into(if both { 100.0 } else { 10.0 })
                    }}
                    h=10.0
                    fill=0x00FF00
                />
            </col>
        }
    }

    /// One interface, three origins: a signal the body owns, a box the body roots, and an axis read
    /// off another instance. Nothing here hands the row a group of its own.
    #[axes]
    pub struct BannerAxes {
        open: bool,
        hovered: bool,
    }

    #[component]
    fn Banner(#[axe(group)] axes: BannerAxes) -> impl IntoElement {
        let open = use_signal(true);
        let row = use_ref();
        let source = row.clone();
        expose!(open = open);
        expose!(hovered = source.axis::<bool>("hovered"));
        let shown = open;
        view! {
            <g @=axes w=60.0 h=40.0 fill=0x222222>
                <g ref={row} w=60.0 h=40.0 visible={move || shown.get()} fill=0x444444 />
            </g>
        }
    }

    #[component]
    pub fn Page() -> impl IntoElement {
        view! {
            <col w=200.0 h=200.0>
                <Banner if @hovered { fill=0x00FF00 } />
            </col>
        }
    }
}

use probe::{FormProps, PageProps};

/// The first node whose resolved width matches `w` — the probe's own marker, since a derived width
/// is the only thing that changes in it.
fn leaves(engine: &Engine) -> Vec<(NodeId, f32)> {
    engine.with_arena(|arena, root| {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let children = arena.children(id);
            if children.is_empty() {
                out.push((id, arena.get(id).resolved_rect.width));
            }
            stack.extend(children);
        }
        out
    })
}

fn frame(engine: &mut Engine) {
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
}

#[test]
fn two_children_configure_a_third_with_no_signal_of_their_own() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("form", || FormProps::props().build());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    frame(&mut engine);

    let widths = |engine: &Engine| {
        let mut out: Vec<f32> = leaves(engine).into_iter().map(|(_, w)| w).collect();
        // The walk is a stack, so siblings come back reversed; the probe orders by value, since the
        // only thing it asserts is which widths are on screen.
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out
    };
    assert_eq!(
        widths(&engine),
        vec![10.0, 40.0, 40.0],
        "the reader starts unsatisfied: neither field is valid yet"
    );

    // Two clicks on the first field make it valid; the second is still untouched.
    for _ in 0..2 {
        engine.queue_pointer_down(10.0, 8.0);
        engine.queue_pointer_up(10.0, 8.0);
        frame(&mut engine);
    }
    assert_eq!(
        widths(&engine),
        vec![10.0, 40.0, 40.0],
        "one valid field is not both"
    );

    // Two clicks on the second: now the derived box widens, with no signal in the caller.
    for _ in 0..2 {
        engine.queue_pointer_down(10.0, 30.0);
        engine.queue_pointer_up(10.0, 30.0);
        frame(&mut engine);
    }
    assert_eq!(
        widths(&engine),
        vec![40.0, 40.0, 100.0],
        "a prop derived from two children's axes follows both"
    );
    assert!(
        leaves(&engine)
            .iter()
            .any(|(_, w)| (*w - 100.0).abs() < 0.01),
        "and the width is the one that reached layout"
    );
}

#[test]
fn a_body_publishes_an_axis_it_does_not_own() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("page", || PageProps::props().build());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    frame(&mut engine);

    // The banner is the node that publishes `open`: every `<g>` declares the engine's `hovered`, so
    // that name identifies nothing, and the interface's own declared name identifies one node.
    let banner = engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if arena.axes_of(id).is_some_and(|bits| bits.declares("open")) {
                return id;
            }
            stack.extend(arena.children(id));
        }
        panic!("no node publishes the banner's interface");
    });
    assert!(
        !engine.with_arena(|arena, _| arena.axes_of(banner).unwrap().handle.has("hovered")),
        "the banner starts unhovered"
    );

    // Hover the inner row: the store the banner republishes flips, the write reaches the banner's
    // own node through the read recorded by `expose!`, and the caller's arm resolves.
    engine.queue_pointer_move(30.0, 20.0);
    frame(&mut engine);

    assert!(
        engine.with_arena(|arena, _| arena.axes_of(banner).unwrap().handle.has("hovered")),
        "the row's hovered axis reached the interface that republishes it"
    );

    engine.queue_pointer_move(400.0, 400.0);
    frame(&mut engine);
    assert!(
        !engine.with_arena(|arena, _| arena.axes_of(banner).unwrap().handle.has("hovered")),
        "and it withdraws when the pointer leaves"
    );
}
