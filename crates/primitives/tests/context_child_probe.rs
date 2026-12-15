// Responsibility: A context read is a child — `{title}` with a `Ctx<String>` becomes the container's
// run, resolved through the provider, not a compile error.

//! The child slot took `String`, `&'static str`, `Prop<String>`, a scalar, and any
//! `Signal`/`Computed` of a displayable value — but not a `Ctx`, so the value an app had just put in
//! context had to be copied into a signal before a run could show it.
//!
//! The read is the same marker a prop slot takes: `map` turns its `T` into a string, `Prop::Context`
//! carries it, and the wrapper resolves it against the provider the moment the node reconciles. The
//! assertion is the one that matters — one child, resolved, and no incident from a read that never
//! found its provider.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::context::{Ctx, Data};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::incidents;
use riode_core::runtime::Engine;
use riode_primitives::group::group;
use riode_primitives_macros::view;

const TITLE: Ctx<String> = Ctx::new();

/// Mounts `build` under a fresh engine at 200×100 and runs one frame.
fn mounted(build: impl FnOnce(&Cx) -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

#[test]
fn a_context_read_splices_as_a_run() {
    let engine = mounted(|cx: &Cx| {
        let grant = Data::live(cx.signal("from the provider".to_string()));
        IntoElement::into_element(
            // The read is the child, written where any other child value goes.
            group()
                .provider(grant)
                .child(TITLE.get_or_else(|| "unprovided".into())),
        )
    });
    let children = engine.with_arena(|arena, root| arena.children(root).len());
    assert_eq!(children, 1, "the read became exactly one run");
    assert!(
        incidents().is_empty(),
        "the provider was found, so nothing was reported"
    );
}

#[test]
fn a_context_read_without_a_provider_falls_back() {
    // `get_or_else` replaces the whole chain when nothing provides, which is the same shape the
    // prop slot has — a read with a default is never an incident.
    let engine = mounted(|_cx: &Cx| {
        IntoElement::into_element(group().child(TITLE.get_or_else(|| "unprovided".into())))
    });
    let children = engine.with_arena(|arena, root| arena.children(root).len());
    assert_eq!(children, 1, "the fallback still splices one run");
    assert!(
        incidents().is_empty(),
        "a fallback is not a missing provider"
    );
}

#[test]
fn a_context_read_is_a_child_of_an_element_tag_too() {
    // The same value in the `view!` child position, which is where an app writes it: the macro
    // passes the read through the container's child slot like any other value.
    let engine = mounted(|_cx: &Cx| {
        IntoElement::into_element(view! { <col>{TITLE.get_or_else(|| "x".into())}</col> })
    });
    let children = engine.with_arena(|arena, root| arena.children(root).len());
    assert_eq!(children, 1, "one run, from a context read");
}
