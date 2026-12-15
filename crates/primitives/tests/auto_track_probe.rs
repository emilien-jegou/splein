// Responsibility: Proof that `auto-rows`/`auto-cols` size the tracks past a stated list.

//! A list sizes what it names. Everything after its last entry is an *implicit* track, and the
//! default is the one every list keeps: content-sized. `auto-rows=` states the one size they all
//! take instead, and it is physical, like `gap-x`/`gap-y` — `auto-rows` is vertical on either tag.
//!
//! Three facts, none of which the schema can show: a length replaces the bands' own heights, a
//! weighted value divides what the stated tracks did not use, and `fit` — or nothing at all — stays
//! content-sized.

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

    /// Five children in three fixed columns: `auto-rows=160` states both bands, and the `h="fill"`
    /// child reads the band it lands in rather than its own content.
    #[component]
    fn Bands() -> impl IntoElement {
        view! {
            <g w=1600.0 h=800.0>
                <row key={"fixed"} w=320.0 h=600.0 cols="100pt | 100pt | 100pt" auto-rows=160 gap=10.0>
                    <g key={"a"} w=20.0 h=20.0 />
                    <g key={"b"} w=20.0 h=20.0 />
                    <g key={"c"} w=20.0 h=20.0 />
                    <g key={"d"} w=20.0 h=20.0 />
                    <g key={"e"} w=20.0 h="fill" />
                </row>

                // The same layout with no implicit size: the second band is as tall as its children.
                <row key={"natural"} w=320.0 h=600.0 cols="100pt | 100pt | 100pt" gap=10.0>
                    <g key={"na"} w=20.0 h=20.0 />
                    <g key={"nb"} w=20.0 h=20.0 />
                    <g key={"nc"} w=20.0 h=20.0 />
                    <g key={"nd"} w=20.0 h=20.0 />
                </row>

                // `fill` is a *share*: the two bands divide what the container has left over.
                <row key={"share"} w=200.0 h=400.0 cols="100pt | 100pt" auto-rows="fill" gap=0.0>
                    <g key={"sa"} w=20.0 h=20.0 />
                    <g key={"sb"} w=20.0 h=20.0 />
                    <g key={"sc"} w=20.0 h=20.0 />
                    <g key={"sd"} w=20.0 h="fill" />
                </row>

                // The vertical mirror: on a `<col>` the implicit tracks are columns.
                <col key={"columns"} w=600.0 h=400.0 rows=2 auto-cols=240 gap=10.0>
                    <g key={"ca"} w=20.0 h=20.0 />
                    <g key={"cb"} w=20.0 h=20.0 />
                    <g key={"cc"} w=20.0 h=20.0 />
                </col>
            </g>
        }
    }

    fn engine() -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || BandsProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(1600)
            .height(800)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// Every coordinate below is relative to the container it belongs to: what the assertions are
    /// about is the offset inside the space that container was given.
    ///
    /// Read absolutely and subtracted, because [`Engine::rect`] is *parent-local*: subtracting one
    /// box's local coordinate from another's measures the distance between their parents, not the
    /// offset of one inside the other.
    fn offset(engine: &Engine, container: &str, child: &str) -> (f32, f32) {
        let box_ = engine
            .absolute_rect(container)
            .expect("the container is laid out");
        let inside = engine.absolute_rect(child).expect("the child is laid out");
        (inside.x - box_.x, inside.y - box_.y)
    }

    #[test]
    fn an_implicit_row_takes_the_stated_size() {
        let engine = engine();
        assert_eq!(
            offset(&engine, "fixed", "d"),
            (0.0, 170.0),
            "the first band is 160 whatever its children measure, so the second starts at 160 + 10"
        );
        let fill = engine.rect("e").expect("the filling child is laid out");
        assert_eq!(
            fill.height, 160.0,
            "`h=\"fill\"` reads the implicit band it lands in"
        );
    }

    #[test]
    fn a_band_past_the_list_is_content_sized_by_default() {
        let engine = engine();
        assert_eq!(
            offset(&engine, "natural", "nd"),
            (0.0, 30.0),
            "no implicit size: the band is its children's 20 plus the gap"
        );
    }

    #[test]
    fn a_weighted_implicit_row_divides_what_is_left() {
        let engine = engine();
        assert_eq!(
            offset(&engine, "share", "sd"),
            (100.0, 200.0),
            "two weighted bands in 400 are 200 each, and the fourth child opens the second one"
        );
        let fill = engine.rect("sd").expect("the filling child is laid out");
        assert_eq!(fill.height, 200.0, "and a `fill` child takes its band");
    }

    #[test]
    fn the_vertical_mirror_sizes_implicit_columns() {
        let engine = engine();
        assert_eq!(
            offset(&engine, "columns", "cc"),
            (250.0, 0.0),
            "`auto-cols=240` puts the second column at 240 + 10"
        );
    }
}
