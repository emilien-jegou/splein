// Responsibility: Proof that `min()`/`max()` bound an *item's* size in a real layout.

//! The track half of this vocabulary has its own tests (`tracks_tests`, `track_tests`); what this
//! probe pins is the item half, which needs a different door: `w` and `h` lower through the `size`
//! grammar into a `Size`, and a bound is not a `Size` — it is the `Sizing` the `clamp` door already
//! writes. So `min(<size>, <px>)` is the size with a ceiling and `max(<size>, <px>)` is the size with
//! a floor, written onto the same style fields `max_w`/`min_w` write.
//!
//! Two facts have to hold, and neither is visible from the grammar alone: the bound reaches the
//! node's style (a prop that stopped at the element would pass every parse test), and the layout
//! honours it against a container that would otherwise give the box more or less room.
//!
//! `min`/`max` are symmetric, as they are in CSS, so the pixel operand may sit on either side — the
//! second case below writes it first.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Sizing};
use riode_core::prelude::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Four boxes in a 2000 px row — wide enough that nothing has to give way, so each width is the
    /// size and its bound rather than a consequence of the line: a percentage capped at 600, a
    /// percentage floored at 200, a weighted size capped at 150, and the same cap written the other
    /// way round.
    #[component]
    fn Bounds() -> impl IntoElement {
        view! {
            <row key={"bounds"} w=2000.0 h=100.0 gap=0.0>
                <g key={"capped"} w="min(100%, 600pt)" />
                <g key={"floored"} w="max(30%, 200pt)" />
                <g key={"weighted"} w="min(fill(2), 150pt)" />
                <g key={"plain"} w="min(600pt, 100%)" />
            </row>
        }
    }

    /// Both bounds in one word. Its own row, because a bound probe that adds a box to a row changes
    /// what the other boxes are given — the assertion is about the word, not about the census.
    #[component]
    fn Clamped() -> impl IntoElement {
        view! {
            <row key={"clamped-host"} w=2000.0 h=100.0 gap=0.0>
                <g key={"clamped"} w="clamp(300pt, fill, 400pt)" />
            </row>
        }
    }

    /// The same two words on the cross axis, in a 400-tall column.
    #[component]
    fn Tall() -> impl IntoElement {
        view! {
            <col key={"tall"} w=100.0 h=400.0 gap=0.0>
                <g key={"short"} h="min(100%, 120pt)" />
                <g key={"tall"} h="max(10%, 200pt)" />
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

    /// What the node's own style says, which is the half a layout assertion cannot see: the intent,
    /// and the bound it declares.
    fn stated(engine: &Engine, key: &str) -> (Size, Option<f32>, Option<f32>) {
        let id = engine.nodes().id(key).expect("the node exists");
        engine.with_arena(|arena, _root| {
            let style = &arena.get(id).style;
            (style.width, style.min_width, style.max_width)
        })
    }

    fn box_(engine: &Engine, key: &str) -> ResolvedRect {
        engine.absolute_rect(key).expect("the box is laid out")
    }

    #[test]
    fn a_bound_caps_or_floors_the_size_it_names() {
        let engine = engine("bounds-host", || BoundsProps::props().build(), 2000, 100);

        // `min(100%, 600)`: 100% of 2000 is 2000, and the ceiling is what decides.
        assert_eq!(
            stated(&engine, "capped"),
            (Size::Percent(1.0), None, Some(600.0)),
            "the bound is written on the same field `max_w` writes"
        );
        assert_eq!(box_(&engine, "capped").width, 600.0);

        // `max(30%, 200)`: 30% of 2000 is 600, which the floor leaves alone.
        assert_eq!(
            stated(&engine, "floored"),
            (Size::Percent(0.3), Some(200.0), None)
        );
        assert_eq!(box_(&engine, "floored").width, 600.0);

        // A weighted size takes the whole leftover (weight 2 against none) and the ceiling stops it.
        assert_eq!(box_(&engine, "weighted").width, 150.0, "capped mid-share");

        // Symmetry: the pixel operand on the left is the same box as on the right.
        assert_eq!(
            stated(&engine, "plain"),
            (Size::Percent(1.0), None, Some(600.0))
        );
    }

    /// `clamp(floor, size, ceiling)` — the one word a *weighted* box needs, and the reason a `view!`
    /// never calls `Sizing::clamp`: the grammar reads it into the same two style fields `min-w` and
    /// `max-w` write, so the two spellings are one box rather than two code paths that agree.
    #[test]
    fn clamp_states_both_bounds_in_one_word() {
        let engine = engine("clamped-host", || ClampedProps::props().build(), 2000, 100);
        assert_eq!(
            stated(&engine, "clamped"),
            (Size::fill(), Some(300.0), Some(400.0))
        );
        assert_eq!(
            box_(&engine, "clamped").width,
            400.0,
            "a share with the space to spare, held at its own ceiling"
        );
    }

    #[test]
    fn a_bound_reads_the_cross_axis_the_same_way() {
        let engine = engine("tall-host", || TallProps::props().build(), 100, 400);
        let style = engine.nodes().id("short").expect("the node exists");
        let (intent, min, max) = engine.with_arena(|arena, _root| {
            let style = &arena.get(style).style;
            (style.height, style.min_height, style.max_height)
        });
        assert_eq!((intent, min, max), (Size::Percent(1.0), None, Some(120.0)));
        assert_eq!(box_(&engine, "short").height, 120.0);
        assert_eq!(
            box_(&engine, "tall").height,
            200.0,
            "10% of 400 floored at 200"
        );
    }

    /// The escape hatch stays the escape hatch: `clamp` is the same value spelled in Rust, so a
    /// `Sizing` built by hand and a bounded attribute are one box.
    #[test]
    fn a_built_sizing_and_a_bounded_literal_agree() {
        assert_eq!(
            Sizing::of(Size::Percent(1.0)).capped(600.0).fold(),
            (Size::Percent(1.0), None, Some(600.0))
        );
        assert_eq!(
            Sizing::of(Size::Percent(0.3)).floored(200.0).fold(),
            (Size::Percent(0.3), Some(200.0), None)
        );
    }
}
