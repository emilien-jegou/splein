// Responsibility: Proof that `@available` is a breakpoint an element can read, and that it settles.

//! `cols=4 if @available.w < 640.0 { cols=2 }` is the headline case: no observer, no signal threaded
//! from the window, no rebuild — the element asks the room its parent offered and repartitions the
//! same children. Three facts have to hold, and the schema shows none of them:
//!
//! - the axis is the **offer**, published by the layout pass from the parent's constraint, so it
//!   cannot feed back into the width it decides;
//! - the write lands one frame after the constraint, because the offer is a product of the parent's
//!   pass — the probe settles two frames for exactly that reason;
//! - a box nobody offered anything reads [`Available::NONE`] (unbounded), so a condition is false
//!   before the first layout instead of true.
//!
//! The comparison writes `640.0`, not `640`: the axis is `f32` and the condition is a Rust
//! expression, so the literal carries the type. That is a compile error with a clear message rather
//! than a silent conversion.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Available;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Four columns while there is room, two when there is not.
    #[component]
    fn Cards() -> impl IntoElement {
        view! {
            <row key={"cards"} w="fill" cols=4 gap=10.0 if @available.w < 400.0 { cols=2 }>
                <g key={"a"} h=20.0 />
                <g key={"b"} h=20.0 />
                <g key={"c"} h=20.0 />
                <g key={"d"} h=20.0 />
            </row>
        }
    }

    /// A 900-wide parent: the row is offered 900, so the arm is inert and four columns stand.
    ///
    /// The wrapper is the window-sized root, because a *root* takes the window's tight bound whatever
    /// it states — a fixed root stretches with the window, which is the solver's rule and not this
    /// probe's subject.
    #[component]
    fn Wide() -> impl IntoElement {
        view! {
            <g key={"wide-root"} w="fill" h="fill">
                <g key={"wide"} w=900.0 h=200.0>
                    <Cards />
                </g>
            </g>
        }
    }

    /// The same row in a 300-wide parent: the offer is under the breakpoint, so two columns.
    #[component]
    fn Narrow() -> impl IntoElement {
        view! {
            <g key={"narrow-root"} w="fill" h="fill">
                <g key={"narrow"} w=300.0 h=200.0>
                    <Cards />
                </g>
            </g>
        }
    }

    fn engine(key: &'static str, props: fn() -> Element, w: u32, h: u32) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed(key, props);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(w)
            .height(h)
            .call();
        runtime.borrow_mut().end_build_window(true);
        settle(&mut engine);
        engine
    }

    /// Two frames: the parent's pass publishes the offer on the first, and the props it gates
    /// re-resolve on the second. A third would be a fourth if the write were per frame, which is the
    /// one thing this cannot become.
    fn settle(engine: &mut Engine) {
        for _ in 0..3 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }
    }

    /// Where the third card lands: the same line as the first two under four columns, and wrapped
    /// onto the second line under two.
    fn third(engine: &Engine) -> (f32, f32) {
        let row = engine.absolute_rect("cards").expect("the row is laid out");
        let c = engine
            .absolute_rect("c")
            .expect("the third card is laid out");
        (c.x - row.x, c.y - row.y)
    }

    /// Where the second card sits, relative to the row, with the width it was given.
    fn second(engine: &Engine) -> (f32, f32, f32) {
        let row = engine.absolute_rect("cards").expect("the row is laid out");
        let b = engine
            .absolute_rect("b")
            .expect("the second card is laid out");
        (b.x - row.x, b.y - row.y, b.width)
    }

    #[test]
    fn a_wide_offer_keeps_the_stated_count() {
        let engine = engine("wide-host", || WideProps::props().build(), 1000, 400);
        let (x, y, width) = second(&engine);
        assert_eq!(
            (x, y, width),
            (227.5, 0.0, 217.5),
            "four columns of 217.5 with 10 px gaps, the second beside the first"
        );
        assert_eq!(third(&engine), (455.0, 0.0), "and all four on one line");
    }

    #[test]
    fn a_narrow_offer_takes_the_arm() {
        let engine = engine("narrow-host", || NarrowProps::props().build(), 1000, 400);
        let (x, y, width) = second(&engine);
        assert_eq!(
            (x, y, width),
            (155.0, 0.0, 145.0),
            "two columns of 145: the second card is beside the first, not on the next line"
        );
        assert_eq!(
            third(&engine),
            (0.0, 30.0),
            "and the third wraps under them, one 20 px line plus the 10 px gap — the whole \
             difference the offer made"
        );
    }

    /// The offer is a value with a default, and the default is unbounded rather than zero: a
    /// condition written against a box that has never been laid out is false, not true.
    #[test]
    fn an_unoffered_box_reads_unbounded() {
        assert_eq!(Available::NONE.w, f32::INFINITY);
        assert_eq!(Available::NONE.h, f32::INFINITY);
        assert!(
            !(Available::NONE.w < 640.0),
            "`@available.w < 640.0` must be false before the first pass"
        );
    }
}
