// Responsibility: End-to-end proof that a component opts in to the positional item props through an
// `#[prop(expand)]` record, and that a component which does not cannot be reached by them.

//! The rule the user set: placement is *not* forwarded automatically. A component that wants
//! `span=(3, 1)` on its tag declares `#[prop(expand)] placement: SlotProps` and spreads the record
//! onto its own root box, which is what these tests drive end to end.
//!
//! The other half — a component that declares nothing refusing `span` with its name — is the
//! dispatch macro's compile error (`is not an attribute of …`). It is not asserted here: the
//! workspace vendors no UI-test harness, and a bare `compile_fail` doctest cannot tell one refusal
//! from another. The opt-in is therefore pinned twice: by the record applying, and by `SlotProps`
//! being an ordinary `#[props]` bundle no component gets by default.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives::group::SlotProps;
use riode_primitives::SlotProps_attrs;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// The opt-in: one record, spread onto the root, and the tag gains the five placement props.
    #[component]
    fn Header(#[prop(expand)] placement: SlotProps) -> impl IntoElement {
        view! {
            <g {..placement} h=20.0>
                <g key="header-mark" w=10.0 h=10.0 />
            </g>
        }
    }

    /// A box narrower than the cell it lands in, which is the case `self-justify` has something to
    /// move: a component whose root fills its cell has no slack to align in.
    #[component]
    fn Chip(#[prop(expand)] placement: SlotProps) -> impl IntoElement {
        view! { <g {..placement} w=20.0 h=20.0 /> }
    }

    #[component]
    fn Rows() -> impl IntoElement {
        view! {
            <row w=600.0 h=200.0 cols=3 rows="100pt | 100pt" gap=0.0>
                <Header key="spanning" span=(3, 1) />
                <Header key="placed" at=(0, 1) span=(2, 1) />
                <Chip key="justified" self-justify="end" />
            </row>
        }
    }

    fn engine(key: &'static str, props: fn() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed(key, props);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// A spanning component covers all three tracks, and the component after a pinned one lands in
    /// the cell the coordinate named — the span reached the root box the component returned.
    #[test]
    fn an_expanded_record_puts_the_span_on_the_component_root() {
        let engine = engine("rows", || RowsProps::props().build());
        let spanning = engine
            .rect("spanning")
            .expect("the spanning header is laid out");
        assert_eq!(spanning.width, 600.0, "three 200 px tracks, no gaps");
        assert_eq!(spanning.height, 20.0);
        let placed = engine
            .rect("placed")
            .expect("the pinned header is laid out");
        assert_eq!(
            (placed.x, placed.y),
            (0.0, 100.0),
            "`at=(0, 1)` is the second row, first column"
        );
    }

    /// The per-item alignment rides the same record, so a component can place itself on either axis.
    #[test]
    fn an_expanded_record_carries_the_self_props() {
        let engine = engine("rows", || RowsProps::props().build());
        let justified = engine
            .rect("justified")
            .expect("the justified header is laid out");
        assert_eq!(
            justified.x, 580.0,
            "its 200 px cell starts at 400, and `self-justify=end` sends a 20 px box to the end"
        );
    }
}
