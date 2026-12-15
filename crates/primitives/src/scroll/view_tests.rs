// Responsibility: Proof of the bare flag a viewport states as a word — `no-bounce` takes the rubber
// band away, read from the same bit the physics sees.

use super::*;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives_macros::view;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// The probe's grip on the viewport's own handle: a component cannot return one to a test.
    static HANDLE: RefCell<Option<ScrollHandle>> = const { RefCell::new(None) };
}

/// The counterfactual: a viewport that states nothing bounces.
#[component]
fn Banded() -> impl IntoElement {
    let handle = use_scroll(0.0);
    HANDLE.with(|slot| *slot.borrow_mut() = Some(handle.clone()));
    view! {
        <scroll axis="y" w="fill" h="fill" handle=handle>
            <g w=100.0 h=400.0 />
        </scroll>
    }
}

/// The same viewport, declining the band.
#[component]
fn Bandless() -> impl IntoElement {
    let handle = use_scroll(0.0);
    HANDLE.with(|slot| *slot.borrow_mut() = Some(handle.clone()));
    view! {
        <scroll axis="y" w="fill" h="fill" no-bounce handle=handle>
            <g w=100.0 h=400.0 />
        </scroll>
    }
}

/// What the motion ended up believing, once a few frames have published it.
fn bounce_of(build: fn(&Cx) -> Element) -> bool {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("viewport", || build(&cx));
    let handle = HANDLE
        .with(|slot| slot.borrow().clone())
        .expect("the probe ran");
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    handle.y.motion().borrow().bounce
}

#[test]
fn no_bounce_takes_the_band_away() {
    assert!(
        bounce_of(|cx| { cx.enter_keyed("banded", || view! { <Banded /> }.into_element()) }),
        "a plain viewport stopped bouncing"
    );
    assert!(
        !bounce_of(|cx| { cx.enter_keyed("bandless", || view! { <Bandless /> }.into_element()) }),
        "`no-bounce` left the rubber band in place"
    );
}
