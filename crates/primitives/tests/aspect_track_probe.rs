// Responsibility: Proof that `aspect-ratio` resolves from a track cell's width, on either size intent.

//! A ratio needs a width to divide. The prop fires from a `Fixed` width, a percentage, a `fill`, and
//! — since a cell hands its child a *tight* box — a `fit` width inside a track, where "as wide as the
//! content" and "as wide as the cell" are the same width.
//!
//! What it cannot do is invent a width: a `fit` width *is* the content's, so a box with none stays 0
//! tall. That row is here so "the ratio did nothing" stays distinguishable from a layout bug.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

/// Sixteen by nine, as the ratio the layout divides by.
const WIDE: f32 = 16.0 / 9.0;

mod probe {
    use super::*;

    #[component]
    fn Ratios() -> impl IntoElement {
        view! {
            <g w=2000.0 h=900.0>
                // A track states the width, and the child takes it: 320 wide, so 180 tall.
                <row key={"fixed"} w=600.0 h=400.0 cols="320pt | fill" gap=0.0>
                    <g key={"fill"} w="fill" h="fit" aspect-ratio="16:9" />
                    <g key={"rest"} w="fill" h=20.0 />
                </row>

                // The same cell, but the child's width is *content*, which inside a tight cell is
                // the cell: the ratio still has a width to divide.
                <row key={"content"} w=600.0 h=400.0 cols="320pt | fill" gap=0.0>
                    <g key={"fit"} w="fit" h="fit" aspect-ratio="16:9" />
                    <g key={"rest2"} w="fill" h=20.0 />
                </row>

                // A derived count: the width comes from `clamp`, and the height follows it.
                <row
                    key={"auto"}
                    w=620.0
                    h=400.0
                    cols="repeat(auto, clamp(180pt, fill, 320pt))"
                    gap=0.0
                >
                    <g key={"a1"} w="fill" h="fit" aspect-ratio="16:9" />
                    <g key={"a2"} w="fill" h="fit" aspect-ratio="16:9" />
                    <g key={"a3"} w="fill" h="fit" aspect-ratio="16:9" />
                </row>

                // `fit` with no content: the width *is* the content's, so there is none to divide.
                <row key={"loose"} w=600.0 h=200.0 gap=0.0>
                    <g key={"unbounded"} w="fit" h="fit" aspect-ratio="16:9" />
                </row>
            </g>
        }
    }

    fn engine() -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || RatiosProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(2000)
            .height(900)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    #[test]
    fn a_fill_width_in_a_track_takes_its_height_from_the_cell() {
        let engine = engine();
        let image = engine.rect("fill").expect("the ratio's box is laid out");
        assert_eq!(image.width, 320.0, "the state track is the width");
        assert_eq!(image.height, 180.0, "320 / (16/9) is 180");
    }

    #[test]
    fn a_content_width_in_a_track_reads_the_cell() {
        let engine = engine();
        let image = engine.rect("fit").expect("the ratio's box is laid out");
        assert_eq!(
            image.width, 320.0,
            "inside a cell, content-sized is the cell"
        );
        assert_eq!(
            image.height, 180.0,
            "a tight cell gives a `fit` width the width the ratio needs"
        );
    }

    #[test]
    fn a_derived_track_widths_the_ratio_every_pass() {
        let engine = engine();
        for key in ["a1", "a2", "a3"] {
            let image = engine.rect(key).expect("every repeated track is laid out");
            assert!(
                image.width > 180.0 && image.width < 320.0,
                "{key} sits inside its clamp: {}",
                image.width
            );
            assert!(
                (image.height - image.width / WIDE).abs() < 0.5,
                "{key}: {} tall for {} wide is not 16:9",
                image.height,
                image.width
            );
        }
    }

    #[test]
    fn a_content_sized_box_with_no_content_has_no_height_to_derive() {
        let engine = engine();
        let unbounded = engine.rect("unbounded").expect("the box is laid out");
        assert_eq!(
            unbounded.height, 0.0,
            "a `fit` width is the content's: with none, the ratio has nothing to divide"
        );
    }
}
