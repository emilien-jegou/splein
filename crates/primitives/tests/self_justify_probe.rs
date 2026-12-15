// Responsibility: End-to-end proof that `self-justify` and `self-place` place one box inside the
// share its container gave it, and that sizing still wins over both.

//! `self-align` has its own evidence in `self_align_probe`; this is the other axis. Three facts are
//! pinned here, and they are the whole contract:
//!
//! - A box that states `self-justify` **claims its line's leftover**, so one item can be pushed to
//!   the end of a row without a spacer `<g w="fill" />` standing in for it. Its siblings do not move:
//!   the air it swallows was after them.
//! - A track cell offers its width and the box decides how much of it to occupy, so a stated `w=100`
//!   in a `300` column is 100 wide at the cell's start, with `self-justify` saying where in it.
//! - A `fill` box owns every pixel it was offered. It has nothing left to move through, so the prop
//!   looks ignored — the same rule `self-align` follows, for the same reason.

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

    #[component]
    fn Justified() -> impl IntoElement {
        view! {
            <col w=640.0 h=1200.0>
                // One box pushed to the end of its line: the sibling before it does not move.
                <row key={"line"} w=300.0 h=40.0 gap=0.0 justify="start">
                    <g key={"lead"} w=50.0 h=20.0 />
                    <g key={"trail"} w=50.0 h=20.0 self-justify="end" />
                </row>

                // `self-place` is both axes in one word, and must equal the two props written out.
                <row key={"place"} w=300.0 h=100.0 gap=0.0>
                    <g key={"placed"} w=50.0 h=20.0 self-place="center" />
                </row>
                <row key={"axes"} w=300.0 h=100.0 gap=0.0>
                    <g key={"axial"} w=50.0 h=20.0 self-justify="center" self-align="center" />
                </row>

                // A `fill` box was handed its whole share, so there is no slack to align in.
                <row key={"filled"} w=300.0 h=40.0 gap=0.0>
                    <g key={"filler"} w="fill" h=20.0 self-justify="end" />
                </row>

                // A track cell offers its width; the box decides how much of it to occupy.
                <row key={"cell"} w=300.0 h=60.0 gap=0.0 cols="fill">
                    <g key={"narrow"} w=100.0 h=40.0 self-justify="end" />
                </row>
                <row key={"cell-start"} w=300.0 h=60.0 gap=0.0 cols="fill">
                    <g key={"unstated"} w=100.0 h=40.0 />
                </row>
                <row key={"cell-center"} w=300.0 h=60.0 gap=0.0 cols="fill">
                    <g key={"centered"} w=100.0 h=40.0 self-justify="center" />
                </row>
            </col>
        }
    }

    fn engine() -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || JustifiedProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(640)
            .height(1200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// The whole point of the prop: the trailing box is at the line's end, and the leading one is
    /// still where the flow put it.
    #[test]
    fn a_claimed_line_pushes_one_box_to_the_end_and_leaves_its_sibling() {
        let engine = engine();
        let lead = engine.rect("lead").expect("the leading box is laid out");
        let trail = engine.rect("trail").expect("the trailing box is laid out");
        assert_eq!(
            lead.x, 0.0,
            "the sibling that placed nothing keeps its slot"
        );
        assert_eq!(lead.width, 50.0);
        assert_eq!(
            trail.x, 250.0,
            "the claim swallows the line's leftover, so its box starts where 300 - 50 does"
        );
        assert_eq!(
            trail.width, 50.0,
            "and the box itself is the size it asked for"
        );
    }

    /// `self-place` is one word for two props, and it has to answer exactly what the pair answers —
    /// otherwise it is a second implementation dressed as a shorthand.
    #[test]
    fn self_place_answers_what_the_two_axis_props_answer() {
        let engine = engine();
        let placed = engine
            .rect("placed")
            .expect("the shorthand's box is laid out");
        let axial = engine.rect("axial").expect("the two-prop box is laid out");
        assert_eq!((placed.x, placed.y), (axial.x, axial.y));
        assert_eq!(
            (placed.x, placed.y),
            (125.0, 40.0),
            "centered in a 300-wide share and a 100-tall band"
        );
    }

    /// A box that fills its share has nothing to move through, which is the rule `self-align` states
    /// on the other axis: sizing wins over alignment.
    #[test]
    fn a_filled_box_has_no_slack_to_align_in() {
        let engine = engine();
        let filler = engine.rect("filler").expect("the filled box is laid out");
        assert_eq!(filler.x, 0.0);
        assert_eq!(filler.width, 300.0, "`fill` is the share it was offered");
    }

    /// A cell states the width and the box states its own: 100 of the 300, placed by the cell's own
    /// end rather than by the track's.
    #[test]
    fn a_stated_width_in_a_track_cell_is_placed_inside_the_cell() {
        let engine = engine();
        let narrow = engine.rect("narrow").expect("the narrow box is laid out");
        assert_eq!(
            narrow.width, 100.0,
            "the box decides how much of the cell to occupy"
        );
        assert_eq!(
            narrow.x, 200.0,
            "and `self-justify=end` sends it to the cell's end"
        );
        let centered = engine
            .rect("centered")
            .expect("the centered box is laid out");
        assert_eq!(centered.x, 100.0);
    }

    /// The default is unchanged: a stated box that asks for nothing sits at the start of its cell.
    #[test]
    fn an_unjustified_box_keeps_the_start_of_its_cell() {
        let engine = engine();
        let unstated = engine.rect("unstated").expect("the box is laid out");
        assert_eq!(unstated.width, 100.0);
        assert_eq!(unstated.x, 0.0);
    }
}
