// Responsibility: The unmount census — a subtree that allocates one of every kind a component body can,
// and what the runtime still holds after it leaves.

//! A02 says teardown is a collection of exceptions: hook cells, tickers, post-layout callbacks, task
//! handles, portals and focus stops each have their own retirement path. A probe that checks one
//! registry at a time cannot see the leak that matters — a component that allocates four kinds and
//! releases three looks fine from every single count — so the census is one value covering them all
//! (`ReactiveRuntime::census`), and the assertion is that mounting and unmounting returns the *whole*
//! value to what it was.
//!
//! Nothing here names the kinds it allocates. A component body spends a hook cell, a keyed slot, an
//! effect, a ticker and a post-layout callback; the probe compares censuses, so a sixth kind is
//! covered by adding it to the census (a failure to do that is a field missing from
//! `ResourceCensus`, which review sees, rather than a silent hole in this test).

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{
    use_effect, use_effect_post_layout, use_interval, use_signal, use_signal_keyed, Cx,
    ReactiveRuntime, Signal,
};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Every resource kind a component body can allocate in one go.
    #[component]
    pub(super) fn Allocator() -> impl IntoElement {
        let typed = use_signal(0_u32);
        use_signal_keyed("census-keyed", 0_u32);
        use_effect(move || {
            let _ = typed.get();
            move || {}
        });
        use_interval(0.25, || {});
        use_effect_post_layout(|_dt| {});
        view! { <g w=10.0 h=10.0 /> }
    }
}

mod idle {
    use super::*;

    /// The same box with nothing in it: what the tree is replaced *by*.
    #[component]
    pub(super) fn Empty() -> impl IntoElement {
        view! { <g w=10.0 h=10.0 /> }
    }
}

use idle::EmptyProps;
use probe::AllocatorProps;

/// Builds a root the way the framework does: hooks only exist inside a component body, and a body
/// only has an ambient context inside a build window.
fn root(runtime: &Rc<RefCell<ReactiveRuntime>>, fill: impl FnOnce() -> Element) -> Element {
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(runtime));
    let element = cx.enter_keyed("probe-root", fill);
    runtime.borrow_mut().end_build_window(true);
    element
}

/// The page holding the allocator.
fn busy(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Element {
    root(runtime, || {
        IntoElement::into_element(view! {
            <col w=240.0 h=200.0>
                <Allocator />
            </col>
        })
    })
}

/// The page that replaces it: mounted over the allocator, so the allocator leaves.
fn empty(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Element {
    root(runtime, || {
        IntoElement::into_element(view! {
            <col w=240.0 h=200.0>
                <Empty />
            </col>
        })
    })
}

fn frame(engine: &mut Engine) {
    engine.advance(1.0 / 60.0);
    engine.frame();
}

/// Replacing the root unmounts what was there; this is the census either side of it.
#[test]
fn unmounting_a_subtree_returns_the_whole_census_to_what_it_was() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(empty(&runtime))
        .width(240)
        .height(200)
        .call();
    frame(&mut engine);
    let before = runtime.borrow().census();

    engine.mount(busy(&runtime));
    frame(&mut engine);
    let mounted = runtime.borrow().census();
    assert!(
        mounted.hook_instances > before.hook_instances,
        "the subtree allocated no hook state, so this probe measures nothing: {mounted:?}"
    );
    assert!(
        mounted.post_layout > before.post_layout,
        "the body's post-layout callback was not registered: {mounted:?}"
    );
    assert!(
        mounted.signals > before.signals,
        "the body's hook signals were not allocated: {mounted:?}"
    );
    // The two kinds that read zero for a while: a body built before the engine opened its own build
    // window is *adopted* by the mount, and the sweep used to release everything from the older
    // generation — so `use_effect` never subscribed and `use_interval` never ticked.
    assert!(
        mounted.effects > before.effects,
        "the body's effect was released by the mount instead of adopted: {mounted:?}"
    );
    assert!(
        mounted.tickers > before.tickers,
        "the body's interval was released by the mount instead of adopted: {mounted:?}"
    );
    assert!(
        mounted.total() > before.total(),
        "the subtree allocated nothing to census: {mounted:?}"
    );

    engine.mount(empty(&runtime));
    frame(&mut engine);
    frame(&mut engine);

    let after = runtime.borrow().census();
    assert_eq!(
        after,
        before,
        "unmounting left resources behind: {} more than before",
        after.total().saturating_sub(before.total())
    );
}

/// The census is a value, not an accumulator: two reads of an unchanged tree agree.
///
/// Without this, the probe above could pass against a census that counts something chaotic (an
/// allocation address, a monotonically growing id) and prove nothing at all.
#[test]
fn the_census_is_stable_between_frames() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(busy(&runtime))
        .width(240)
        .height(200)
        .call();
    frame(&mut engine);
    let first = runtime.borrow().census();
    assert_eq!(first, runtime.borrow().census(), "a second read disagreed");
    frame(&mut engine);
    assert_eq!(
        first,
        runtime.borrow().census(),
        "an idle frame changed the census"
    );
}

/// A signal the caller keeps is not a component resource: it outlives the subtree on purpose.
#[test]
fn a_signal_the_caller_holds_survives_the_subtree() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(empty(&runtime))
        .width(240)
        .height(200)
        .call();
    let held: Signal<u32> = engine.signal(7);
    let before = runtime.borrow().census();

    engine.mount(busy(&runtime));
    frame(&mut engine);
    engine.mount(empty(&runtime));
    frame(&mut engine);

    assert_eq!(
        held.get(),
        7,
        "the caller's own signal was disposed with the subtree"
    );
    assert_eq!(
        runtime.borrow().census(),
        before,
        "the caller's signal is the one resource the unmount must not take"
    );
}
