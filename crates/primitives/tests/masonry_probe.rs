// Responsibility: Proof that `pack="masonry"` drops each item into the shortest lane.

//! The lanes are the same resolved tracks either packing uses; what changes is where the *next* item
//! goes. Sequential fills the cells in order, so a track line is as tall as its tallest item and
//! everything shorter leaves a hole underneath. Masonry keeps one running height per lane and picks
//! the shortest, ties going to the leftmost — which is why the fourth card lands under the *first*
//! one here rather than beside the third.
//!
//! The heights are stated so the arithmetic is exact: 100 and 50 fill the two lanes, 80 goes under the
//! 50, and 30 goes under the 100 where 100 is still shorter than 130.
//!
//! The same packing transposed: a `<col>` stacks its lanes down the page and grows them across, so the
//! "shortest lane" is the one whose right edge is furthest back.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Four cards in two 200 px lanes, once packed sequentially and once as masonry.
    #[component]
    fn Gallery() -> impl IntoElement {
        view! {
            <g w=1000.0 h=800.0>
                <row key={"sequential"} w=400.0 h=300.0 cols=2 gap=0.0>
                    <g key={"s1"} h=100.0 />
                    <g key={"s2"} h=50.0 />
                    <g key={"s3"} h=80.0 />
                    <g key={"s4"} h=30.0 />
                </row>

                <row key={"masonry"} w=400.0 h=300.0 cols=2 pack="masonry" gap=0.0>
                    <g key={"m1"} h=100.0 />
                    <g key={"m2"} h=50.0 />
                    <g key={"m3"} h=80.0 />
                    <g key={"m4"} h=30.0 />
                </row>
            </g>
        }
    }

    /// The same packing with a cross gap, which separates items *inside* a lane.
    #[component]
    fn Gapped() -> impl IntoElement {
        view! {
            <row key={"gapped"} w=400.0 h=300.0 cols=2 pack="masonry" gap=12.0>
                <g key={"g1"} h=100.0 />
                <g key={"g2"} h=50.0 />
                <g key={"g3"} h=80.0 />
            </row>
        }
    }

    /// The transposed statement: three 100 px-wide rows' worth of lanes, growing across.
    #[component]
    fn Column() -> impl IntoElement {
        view! {
            <col key={"column"} w=300.0 h=400.0 rows=2 pack="masonry" gap=0.0>
                <g key={"c1"} w=100.0 />
                <g key={"c2"} w=50.0 />
                <g key={"c3"} w=80.0 />
                <g key={"c4"} w=30.0 />
            </col>
        }
    }

    fn engine() -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || GalleryProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(1000)
            .height(800)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    fn column_engine() -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("column-host", || ColumnProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(300)
            .height(400)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// A card's offset inside its container, and its size.
    fn card(engine: &Engine, container: &str, child: &str) -> (f32, f32, f32, f32) {
        // Absolute, because `Engine::rect` is parent-local: the two boxes have different parents,
        // so their local coordinates are not comparable.
        let box_ = engine
            .absolute_rect(container)
            .expect("the container is laid out");
        let inside = engine.absolute_rect(child).expect("the card is laid out");
        (
            inside.x - box_.x,
            inside.y - box_.y,
            inside.width,
            inside.height,
        )
    }

    #[test]
    fn sequential_fills_the_cells_in_order() {
        let engine = engine();
        assert_eq!(card(&engine, "sequential", "s1"), (0.0, 0.0, 200.0, 100.0));
        assert_eq!(card(&engine, "sequential", "s2"), (200.0, 0.0, 200.0, 50.0));
        // The second band starts under the *tallest* item of the first, so the 80 card waits.
        assert_eq!(card(&engine, "sequential", "s3"), (0.0, 100.0, 200.0, 80.0));
        assert_eq!(
            card(&engine, "sequential", "s4"),
            (200.0, 100.0, 200.0, 30.0)
        );
    }

    #[test]
    fn masonry_drops_each_card_into_the_shortest_lane() {
        let engine = engine();
        assert_eq!(card(&engine, "masonry", "m1"), (0.0, 0.0, 200.0, 100.0));
        assert_eq!(card(&engine, "masonry", "m2"), (200.0, 0.0, 200.0, 50.0));
        // 80 goes under the 50, because that lane ends at 50 while the other ends at 100.
        assert_eq!(card(&engine, "masonry", "m3"), (200.0, 50.0, 200.0, 80.0));
        // 30 goes back to the first lane: 100 is now shorter than 130.
        assert_eq!(card(&engine, "masonry", "m4"), (0.0, 100.0, 200.0, 30.0));
    }

    /// The vertical twin: lanes down the page, growth across, ties to the topmost lane.
    #[test]
    fn a_column_masonry_grows_its_rows_across() {
        let engine = column_engine();
        // Two 200 px lanes down the page, each growing across from the left.
        assert_eq!(card(&engine, "column", "c1"), (0.0, 0.0, 100.0, 200.0));
        // The second card takes the other lane: both end at zero, so the tie goes to the next one.
        assert_eq!(card(&engine, "column", "c2"), (0.0, 200.0, 50.0, 200.0));
        // 80 sits beside the 50, because that lane ends at 50 while the other ends at 100.
        assert_eq!(card(&engine, "column", "c3"), (50.0, 200.0, 80.0, 200.0));
        // 30 goes back to the first lane: 100 is now shorter than 130.
        assert_eq!(card(&engine, "column", "c4"), (100.0, 0.0, 30.0, 200.0));
    }

    /// The gap separates items *within* a lane rather than between rows.
    #[test]
    fn the_cross_gap_stacks_inside_a_lane() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("gapped-host", || GappedProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(300)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let row = engine.rect("gapped").expect("the row is laid out");
        let third = engine.rect("g3").expect("the third card is laid out");
        assert_eq!(
            third.y - row.y,
            62.0,
            "the second card in a lane starts 50 + 12 below the lane's top"
        );
    }
}
