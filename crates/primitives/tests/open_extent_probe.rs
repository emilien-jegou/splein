// Responsibility: Pin that an open axis can state its extent from a body — as a prop, which resolves
// where a node is evaluated — and that the statement only ever grows.

use std::cell::RefCell;
use std::rc::Rc;

use probe::FeedProps;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Size};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives::scroll::{open_extent, scroll_area, ExtentAxis, ScrollTrack};
use riode_primitives_macros::view;

/// One feed row, and a viewport showing two of them.
const ROW_H: f32 = 200.0;
const VIEW_H: f32 = 400.0;

thread_local! {
    /// The probe's grip on the offset it drives: a component cannot return a handle to a body.
    static OFFSET: RefCell<Option<Signal<f32>>> = const { RefCell::new(None) };
}

mod probe {
    use super::*;
    use riode_core::reactive::use_signal;

    /// A feed whose rows have no end: the box states an extent it cannot compute, so it states a
    /// prop — and the prop resolves where the node is evaluated, which is where a viewport is
    /// readable.
    ///
    /// It is a `#[component]` because that is what a real app's row is: the scroll view's own
    /// post-layout effect (the one that publishes `visible`) is registered in a component scope, and
    /// a tree built without one publishes nothing at all.
    #[component]
    pub fn Feed() -> impl IntoElement {
        let offset = use_signal(0.0f32);
        OFFSET.with(|slot| *slot.borrow_mut() = Some(offset));
        let height = open_extent()
            .area(scroll_area())
            .track(ScrollTrack::uniform(ROW_H))
            .axis(ExtentAxis::Rows)
            .origin(0.0)
            .call();
        view! {
            <col w="fill" h="fill">
                <scroll
                    axis="y"
                    w="fill"
                    h={Size::Fixed(VIEW_H)}
                    offset=offset
                    thumb-fill={Chain::empty()}
                >
                    <col key="feed" w="fill" h=height />
                </scroll>
            </col>
        }
    }
}

fn height_of(engine: &Engine) -> f32 {
    engine
        .nodes()
        .absolute_rect("feed")
        .expect("the feed box is laid out")
        .height
}

fn settle(engine: &mut Engine) {
    for _ in 0..4 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
}

#[test]
fn an_open_axis_states_an_extent_that_only_grows() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || view! { <Feed /> }.into_element());
    let offset = OFFSET
        .with(|slot| *slot.borrow())
        .expect("the probe's component ran and kept its offset");
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(600)
        .height(400)
        .call();
    runtime.borrow_mut().end_build_window(true);
    settle(&mut engine);

    // Two viewports is the floor the ratchet starts from — a feed that cannot be scrolled is not a
    // feed, and the box states at least one page past the fold.
    let parked = height_of(&engine);
    assert!(
        parked >= 2.0 * VIEW_H,
        "an open axis starts at two viewports, got {parked}"
    );

    // Scroll a page in: the statement follows, so the tail stays reachable.
    offset.set(VIEW_H);
    settle(&mut engine);
    let scrolled = height_of(&engine);
    assert!(
        scrolled > parked,
        "the extent grows as the viewport approaches it: {parked} then {scrolled}"
    );

    // Back to the top: the claim holds, so the thumb cannot grow back.
    offset.set(0.0);
    settle(&mut engine);
    assert_eq!(
        height_of(&engine),
        scrolled,
        "the ratchet never shrinks what it already stated"
    );
}
