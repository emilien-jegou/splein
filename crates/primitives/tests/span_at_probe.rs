// Responsibility: Proof that `span=` and `at=` place a box in its parent's tracks — physically,
// reserved before automatic placement, and refused where the grid cannot hold them.

//! The two props are one fact: `span=(cols, rows)` says how many tracks a box covers and
//! `at=(col, row)` says where it starts, both zero-based and both physical — a column is a column
//! whichever way the parent flows. The placement reserves every stated cell before the cursor runs,
//! so a pinned cell is never taken by a box that came earlier in the traversal.
//!
//! `at=(col, _)` is the partial coordinate: the column is pinned and placement picks the row. `_` is
//! placement's word, not Rust's, which is why the pair is read at macro time.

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

    /// A header across the whole grid, then a sidebar and a body spanning two of three columns.
    #[component]
    fn Spanning() -> impl IntoElement {
        view! {
            <row key={"spanning"} w=600.0 cols=3 gap=0.0>
                <g key={"head"} span=(3, 1) h=50.0 />
                <g key={"side"} h=60.0 />
                <g key={"body"} span=(2, 1) h=70.0 />
            </row>
        }
    }

    /// The review's four-cell grid: an explicit coordinate per box.
    #[component]
    fn Pinned() -> impl IntoElement {
        view! {
            <row
                key={"pinned"}
                w=600.0
                h=400.0
                cols="220pt | fill"
                rows="64pt | fill | 48pt"
                items="stretch"
                gap=0.0
            >
                <g key={"ph"} at=(0, 0) span=(2, 1) />
                <g key={"ps"} at=(0, 1) />
                <g key={"pc"} at=(1, 1) />
                <g key={"pf"} at=(0, 2) span=(2, 1) />
            </row>
        }
    }

    /// One axis pinned, the other chosen by placement.
    #[component]
    fn Partial() -> impl IntoElement {
        view! {
            <row key={"partial"} w=600.0 cols=3 gap=0.0>
                <g key={"first"} h=10.0 />
                <g key={"pinned-column"} at=(0, _) h=10.0 />
                <g key={"third"} h=10.0 />
            </row>
        }
    }

    /// Two boxes naming one cell: the second loses it and goes to the cursor.
    #[component]
    fn Collision() -> impl IntoElement {
        view! {
            <row key={"collision"} w=200.0 cols=2 gap=0.0>
                <g key={"winner"} at=(1, 0) h=10.0 />
                <g key={"loser"} at=(1, 0) h=10.0 />
            </row>
        }
    }

    /// A span wider than the stated list is trimmed to the list.
    #[component]
    fn TooWide() -> impl IntoElement {
        view! {
            <row key={"too-wide"} w=200.0 cols=2 gap=0.0>
                <g key={"wide"} span=(3, 1) h=10.0 />
                <g key={"after"} h=10.0 />
            </row>
        }
    }

    /// The transposed statement: `<col rows=3>` partitions vertically, so `span=(1, 2)` covers two
    /// *rows* — the pair is physical, so its second half is the one that moved.
    #[component]
    fn Vertical() -> impl IntoElement {
        view! {
            <col key={"vertical"} w=600.0 h=300.0 rows=3 gap=0.0>
                <g key={"va"} w=100.0 h="fill" />
                <g key={"vb"} span=(1, 2) w=100.0 h="fill" />
                <g key={"vc"} w=100.0 h="fill" />
            </col>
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
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// A box's offset inside its container, and its size.
    fn inside(engine: &Engine, container: &str, child: &str) -> (f32, f32, f32, f32) {
        // Absolute, because `Engine::rect` is parent-local: the child and its container have
        // different parents, so their local coordinates are not comparable.
        let parent = engine
            .absolute_rect(container)
            .expect("the container is laid out");
        let box_ = engine.absolute_rect(child).expect("the child is laid out");
        (
            box_.x - parent.x,
            box_.y - parent.y,
            box_.width,
            box_.height,
        )
    }

    #[test]
    fn a_span_covers_several_tracks_and_the_next_box_starts_after_it() {
        let engine = engine("spanning-host", || SpanningProps::props().build(), 600, 600);
        // The header covers all three columns.
        assert_eq!(inside(&engine, "spanning", "head"), (0.0, 0.0, 600.0, 50.0));
        // The two boxes of the second band share it: 200 + 400.
        assert_eq!(
            inside(&engine, "spanning", "side"),
            (0.0, 50.0, 200.0, 60.0)
        );
        assert_eq!(
            inside(&engine, "spanning", "body"),
            (200.0, 50.0, 400.0, 70.0)
        );
    }

    #[test]
    fn an_explicit_coordinate_lands_where_it_says() {
        let engine = engine("pinned-host", || PinnedProps::props().build(), 600, 400);
        for k in ["ph", "ps", "pc", "pf"] {
            eprintln!("{k}: {:?}", inside(&engine, "pinned", k));
        }
        assert_eq!(inside(&engine, "pinned", "ph"), (0.0, 0.0, 600.0, 64.0));
        assert_eq!(inside(&engine, "pinned", "ps"), (0.0, 64.0, 220.0, 288.0));
        assert_eq!(inside(&engine, "pinned", "pc"), (220.0, 64.0, 380.0, 288.0));
        assert_eq!(inside(&engine, "pinned", "pf"), (0.0, 352.0, 600.0, 48.0));
    }

    /// A cell is reserved before the cursor runs, so the pinned column is taken from the second line
    /// while the third box keeps the first line.
    #[test]
    fn one_pinned_axis_leaves_the_other_to_placement() {
        let engine = engine("partial-host", || PartialProps::props().build(), 600, 600);
        assert_eq!(inside(&engine, "partial", "first"), (0.0, 0.0, 200.0, 10.0));
        // Column zero of the second line: the first line's column zero is taken by `first`.
        assert_eq!(
            inside(&engine, "partial", "pinned-column"),
            (0.0, 10.0, 200.0, 10.0)
        );
        // The cursor moved past the line the pinned box opened, so the third box follows it there
        // rather than taking the free cell beside the first — CSS's sparse packing, which never
        // goes back for a hole.
        assert_eq!(
            inside(&engine, "partial", "third"),
            (200.0, 10.0, 200.0, 10.0)
        );
    }

    /// Two boxes at one cell is refused rather than overlapped: the loser is placed by the cursor,
    /// which is the free cell the winner left.
    #[test]
    fn a_taken_cell_does_not_become_an_overlap() {
        let engine = engine(
            "collision-host",
            || CollisionProps::props().build(),
            200,
            200,
        );
        assert_eq!(
            inside(&engine, "collision", "winner"),
            (100.0, 0.0, 100.0, 10.0)
        );
        assert_eq!(
            inside(&engine, "collision", "loser"),
            (0.0, 0.0, 100.0, 10.0)
        );
    }

    #[test]
    fn a_span_wider_than_the_stated_tracks_is_trimmed() {
        let engine = engine("too-wide-host", || TooWideProps::props().build(), 200, 200);
        // Two columns stated, three asked for: the box covers the line it can, and the next box
        // starts on the line below rather than beside a box that is not there.
        assert_eq!(inside(&engine, "too-wide", "wide"), (0.0, 0.0, 200.0, 10.0));
        assert_eq!(
            inside(&engine, "too-wide", "after"),
            (0.0, 10.0, 100.0, 10.0)
        );
    }

    /// The pair is physical, so in a `<col>` the second half is the main axis.
    #[test]
    fn a_span_counts_rows_in_a_column() {
        let engine = engine("vertical-host", || VerticalProps::props().build(), 600, 300);
        assert_eq!(inside(&engine, "vertical", "va"), (0.0, 0.0, 100.0, 100.0));
        // Two rows of three: the box covers the second and third.
        assert_eq!(
            inside(&engine, "vertical", "vb"),
            (0.0, 100.0, 100.0, 200.0)
        );
        // No room left in the first column, so the third box opens the second one.
        assert_eq!(
            inside(&engine, "vertical", "vc"),
            (100.0, 0.0, 100.0, 100.0)
        );
    }
}
