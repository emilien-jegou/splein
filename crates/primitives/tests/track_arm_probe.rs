// Responsibility: Proof that a track list (`cols`/`rows`) carries an arm on the element side.

//! A track list is a flow field like `gap` and `wrap`: it lives in one `Prop` (`FlowOverrides`), the
//! snapshot folds it over the static `layout`, and the layout drain re-resolves the tracks — so
//! `if @wide { cols=2 }` repartitions the same children per frame, without the calling body running
//! again and without a second track mechanism to keep in step with the static one.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct LayoutAxes {
        wide: bool,
    }

    /// Four 20px children in a 300px row. One track stacks them down the box; two tracks put the
    /// second child beside the first, at x = 150 — the same children, a different partition.
    #[component]
    fn Grid(#[axe(group)] axes: LayoutAxes) -> impl IntoElement {
        let wide = use_signal(false);
        expose!(wide = wide);
        let toggle = wide;
        view! {
            <row
                key={"grid"}
                @=axes
                w=300.0
                cols=1
                if @wide { cols=2 }
                on:click={move |_| toggle.toggle()}
            >
                <g key={"a"} w=20.0 h=20.0 />
                <g key={"b"} w=20.0 h=20.0 />
                <g key={"c"} w=20.0 h=20.0 />
                <g key={"d"} w=20.0 h=20.0 />
            </row>
        }
    }

    #[component]
    fn Host() -> impl IntoElement {
        view! {
            <g w=300.0 h=300.0>
                <Grid />
            </g>
        }
    }

    #[test]
    fn a_track_arm_repartitions_the_same_children() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || HostProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(300)
            .height(300)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();

        // `cols=1`: one track, so each child opens a new band — the second one sits under the first.
        let b = engine.rect("b").expect("the second child is laid out");
        assert_eq!(
            (b.x, b.y),
            (0.0, 20.0),
            "one 300px track stacks the children"
        );

        // The arm restates the count, and the drain re-resolves the tracks in place.
        let grid = engine.rect("grid").expect("the grid is laid out");
        engine.queue_pointer_down(grid.x + 5.0, grid.y + 5.0);
        engine.queue_pointer_up(grid.x + 5.0, grid.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let b = engine.rect("b").expect("the second child is laid out");
        assert_eq!(
            (b.x, b.y),
            (150.0, 0.0),
            "`if @wide {{ cols=2 }}`: two 150px tracks put the second child beside the first"
        );

        // And it gives the stated count back: `cols=1` is the base, not a leftover.
        let grid = engine.rect("grid").expect("the grid is laid out");
        engine.queue_pointer_down(grid.x + 5.0, grid.y + 5.0);
        engine.queue_pointer_up(grid.x + 5.0, grid.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let b = engine.rect("b").expect("the second child is laid out");
        assert_eq!((b.x, b.y), (0.0, 20.0), "an inert arm gives the field back");
    }
}
