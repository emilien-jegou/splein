// Responsibility: which words a component argument may take, pinned from both sides — the two the
// props builder owns are refused at declaration, and the two that only *look* reserved are props.

//! A reserved word is a word the machinery reads before the prop path. On the component lane that is
//! exactly two names: `key`, because `key=` sets the element's identity, and `surface`, because the
//! builder merges a `SurfaceProps` onto the element the body returns. Both are refused at the
//! argument, so the author reads one sentence instead of a cascade of `expected SurfaceProps, found
//! Option<_>` from the generated record.
//!
//! Every other word that sounds reserved is not. `when` is the call-site conditional bag on a *group*
//! tag only, and `attach` is a builder method an attribute never reaches, so a component may declare
//! a prop of either name and a caller writes it like any other prop — which is what this file pins,
//! so that widening the table later is a deliberate act rather than a side effect.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// A prop named after the group lane's bag attribute: legal, and it reaches the body.
    #[component]
    pub fn Bagged(when: String) -> impl IntoElement {
        view! { <g>{when}</g> }
    }

    /// A prop named after a builder *method*: legal, because no attribute arm claims it.
    #[component]
    pub fn Attached(attach: String) -> impl IntoElement {
        view! { <g>{attach}</g> }
    }
}

use probe::*;

/// Mounts `build` under a fresh engine at 200×200 — a component body needs a runtime in scope.
fn mounted(build: impl FnOnce(&Cx) -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx).into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

#[test]
fn the_names_that_only_look_reserved_are_props() {
    let engine = mounted(|_cx: &Cx| {
        IntoElement::into_element(view! {
            <col>
                <Bagged when="passed as the bag" />
                <Attached attach="named after a method" />
            </col>
        })
    });
    let built = engine.with_arena(|arena, root| arena.children(root).len());
    assert_eq!(built, 2, "both components built");
}
