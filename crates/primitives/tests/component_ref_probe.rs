// Responsibility: End-to-end proof that a handle written on a component tag addresses that component's root box, so a placement can read it.

//! A component tag has no box of its own: the body's root does. So the handle a caller writes on the
//! tag is bound to the root node once the component has mounted (`surface.rs`), and a placement
//! beside the tag reads the component's geometry exactly as it reads a `<g>`'s. Nothing in the
//! component's body has to forward anything: the call site already has a box, it is just one level
//! down.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::ResolvedRect;
use riode_core::input::event::ClickInfo;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// A single-root component: the root is the box a caller's handle addresses.
    #[component]
    fn Badge() -> impl IntoElement {
        view! { <g w=40.0 h=20.0 /> }
    }

    /// The call site: the handle on the *component tag*, then a placement that reads it.
    ///
    /// Written as a plain function so the test can mint the handle it wants to read; a `#[component]`
    /// would own it and keep it private, which is the right default and the wrong shape for a probe.
    pub(crate) fn beside(badge: ElementRef) -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <Badge key="badge" ref={badge.clone()} />
                <g key="follower" absolute left={badge.right()} top=0.0 w=10.0 h=10.0 />
            </g>
        }
    }
}

const HOST: (u32, u32) = (400, 200);

/// Builds the host and lays it out once; returns the engine and the handle the body bound.
///
/// The handle is minted here rather than inside the component so a test can read it — which is the
/// same thing a caller does, one level out.
fn laid_out() -> (Engine, ElementRef) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let handle = ElementRef::new(Rc::clone(&runtime));
    let bound = handle.clone();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("component-ref", || probe::beside(bound).into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(HOST.0)
        .height(HOST.1)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, handle)
}

/// The rect of one keyed box, or a panic naming the key.
fn rect(engine: &Engine, key: &'static str) -> ResolvedRect {
    engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
}

#[test]
fn a_handle_on_a_component_tag_addresses_its_root_box() {
    // The badge's root is 40 wide at x=0, so its right edge is 40 — read from beside the tag, by a
    // box that could not have reached it any other way.
    let (engine, _badge) = laid_out();
    assert_eq!(rect(&engine, "follower").x, 40.0);
}

#[test]
fn a_handle_on_a_component_tag_hears_its_clicks() {
    // The tag's handle is a whole address, not a geometry-only one: the surface binds it to the root
    // node and installs the handle's typed listeners there (`surface.rs`), so a click on the
    // component reaches a subscriber that never named the root.
    let (mut engine, badge) = laid_out();
    let clicks = badge.subscribe::<ClickInfo>();

    engine.queue_pointer_down(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.queue_pointer_up(5.0, 5.0);
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert_eq!(
        clicks.count(),
        1,
        "the component's root carries the handle's channels"
    );
}
