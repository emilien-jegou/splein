// Responsibility: End-to-end proof that `ref=` on a leaf binds its node and its typed channel.

//! A ref bound to a `<text>` subscribed happily and then received nothing: groups and surfaces
//! installed the listener table, leaves had no `bind_ref` at all. This drives the real pointer path
//! over a real text leaf and asserts the handle hears the click the router delivered.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::input::event::ClickInfo;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::text::text;
use riode_primitives_macros::view;

/// A 200×100 window whose only child is one text leaf carrying `handle`.
fn mounted(width: u32, height: u32) -> (Engine, ElementRef) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let handle = ElementRef::new(Rc::clone(&runtime));
    let cx = Cx::new(Rc::clone(&runtime));
    let bound = handle.clone();
    let root: Element = cx.enter_keyed("root", || {
        view! { <text ref={bound.clone()} fs=20>"click me"</text> }.into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(width)
        .height(height)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, handle)
}

#[test]
fn a_ref_on_a_text_leaf_binds_its_node() {
    let (_engine, handle) = mounted(200, 100);

    assert!(
        handle.is_bound(),
        "`ref=` on a leaf reaches the leaf's node"
    );
}

#[test]
fn a_ref_on_a_text_leaf_hears_the_click() {
    let (mut engine, handle) = mounted(200, 100);
    let clicks = handle.subscribe::<ClickInfo>();

    engine.queue_pointer_down(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.queue_pointer_up(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        clicks.count(),
        1,
        "the leaf's node carries its ref's typed listeners, so the click is not lost"
    );
}

/// The same leaf reached through its own `on:click` slot, which must not be swallowed by the typed
/// channel: a slot and a subscriber are two different readers of one dispatch.
#[test]
fn the_slot_and_the_ref_both_hear_the_click() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let handle = ElementRef::new(Rc::clone(&runtime));
    let hits = Rc::new(std::cell::Cell::new(0));
    let bound = handle.clone();
    let root: Element = {
        let hits = Rc::clone(&hits);
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("root", || {
            let slot = Rc::clone(&hits);
            view! {
                <text ref={bound.clone()} on:click={move |_: &ClickInfo| slot.set(slot.get() + 1)}>
                    "click me"
                </text>
            }
            .into_element()
        })
    };
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let clicks = handle.subscribe::<ClickInfo>();

    engine.queue_pointer_down(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.queue_pointer_up(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(hits.get(), 1, "the leaf's own handler slot still fires");
    assert_eq!(
        clicks.count(),
        1,
        "and the ref's subscriber hears the same click"
    );
}

/// `text(...)` is the builder form of the same element: the trait method is the binding, so both
/// spellings install the handle.
#[test]
fn the_builder_form_binds_the_same_way() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let handle = ElementRef::new(Rc::clone(&runtime));
    let leaf: Element = text("click me").bind_ref(handle.clone()).into_element();
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(leaf)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert!(handle.is_bound());
}
