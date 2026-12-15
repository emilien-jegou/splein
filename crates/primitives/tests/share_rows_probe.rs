// Responsibility: End-to-end proof that `share-rows`/`share-cols` give a group of siblings identical
// band boundaries, and that a box naming a group nobody shares is left alone.

//! The pass itself has no unit tests worth writing — what can go wrong is that the resolved list
//! never reaches the member (a prop that stops at the element passes every unit test and changes
//! nothing on screen), or that it reaches the wrong axis. So these run the real engine over a real
//! `view!` and read the boxes back through `Engine::rect`.
//!
//! The headline case is the one subgrid exists for: three cards whose titles are 20/40/60 px tall
//! put every button at the same Y, on the 60 px row the group agreed to.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::incidents;
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[component]
    fn Cards() -> impl IntoElement {
        view! {
            <col w=600.0 h=400.0 gap=0.0>
                // Three cards, titles of 20/40/60: the row every button sits on is the 60 one.
                <row key={"row"} w=600.0 h=200.0 cols="200pt | 200pt | 200pt" gap=0.0>
                    <col key={"a"} share-rows="product" gap=0.0>
                        <g key={"a-title"} w=200.0 h=20.0 />
                        <g key={"a-button"} w=100.0 h=10.0 />
                    </col>
                    <col key={"b"} share-rows="product" gap=0.0>
                        <g key={"b-title"} w=200.0 h=40.0 />
                        <g key={"b-button"} w=100.0 h=10.0 />
                    </col>
                    <col key={"c"} share-rows="product" gap=0.0>
                        <g key={"c-title"} w=200.0 h=60.0 />
                        <g key={"c-button"} w=100.0 h=10.0 />
                    </col>
                </row>

                // A name nobody else answers, beside a card that answers nothing: both keep their
                // own bands, which is the "naming nothing" behaviour spelled two ways.
                <row key={"lone"} w=600.0 h=200.0 cols="200pt | 200pt" gap=0.0>
                    <col key={"alone"} share-rows="nobody" gap=0.0>
                        <g key={"alone-title"} w=200.0 h=20.0 />
                        <g key={"alone-button"} w=100.0 h=10.0 />
                    </col>
                    <col key={"plain"} gap=0.0>
                        <g key={"plain-title"} w=200.0 h=20.0 />
                        <g key={"plain-button"} w=100.0 h=10.0 />
                    </col>
                </row>

                // The transposed case: two rows sharing their *columns*, in a column.
                <col key={"columns"} w=600.0 h=200.0 rows="100pt | 100pt" gap=0.0>
                    <row key={"first"} share-cols="grid" w="fill" gap=0.0>
                        <g key={"first-a"} w=20.0 h=50.0 />
                        <g key={"first-b"} w=40.0 h=50.0 />
                    </row>
                    <row key={"second"} share-cols="grid" w="fill" gap=0.0>
                        <g key={"second-a"} w=60.0 h=50.0 />
                        <g key={"second-b"} w=10.0 h=50.0 />
                    </row>
                </col>
            </col>
        }
    }

    /// The one word the wrong axis stains: a `<col>` that states `share-cols` has no columns to
    /// share, so it is reported and ignored rather than silently transposed.
    #[component]
    fn Misnamed() -> impl IntoElement {
        view! {
            <row w=400.0 h=200.0 cols="200pt | 200pt" gap=0.0>
                <col key={"wrong"} share-cols="product" gap=0.0>
                    <g key={"wrong-title"} w=200.0 h=20.0 />
                    <g key={"wrong-button"} w=100.0 h=10.0 />
                </col>
                <col key={"right"} share-rows="product" gap=0.0>
                    <g key={"right-title"} w=200.0 h=80.0 />
                    <g key={"right-button"} w=100.0 h=10.0 />
                </col>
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
            .height(400)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    fn top(engine: &Engine, key: &str) -> f32 {
        engine.rect(key).expect("the box is laid out").y
    }

    #[test]
    fn three_cards_put_their_buttons_on_one_row() {
        let engine = engine("cards", || CardsProps::props().build());
        assert_eq!(
            top(&engine, "a-title"),
            0.0,
            "the first row starts at the top"
        );
        assert_eq!(
            top(&engine, "a-button"),
            60.0,
            "the tallest title decides the row"
        );
        assert_eq!(top(&engine, "b-button"), 60.0);
        assert_eq!(top(&engine, "c-button"), 60.0);
    }

    /// A group of one shares with nobody, and one card that names nothing is not in a group at all:
    /// both are the card's own bands, so the button sits directly under its own title.
    #[test]
    fn a_name_nobody_answers_leaves_the_bands_alone() {
        let engine = engine("cards", || CardsProps::props().build());
        assert_eq!(top(&engine, "alone-button"), 20.0);
        assert_eq!(top(&engine, "plain-button"), 20.0);
    }

    /// The transposed spelling: two rows in a column share the *columns* their children stack into,
    /// so the second row's second column starts where the first row's does.
    #[test]
    fn a_pair_of_rows_shares_its_columns() {
        let engine = engine("cards", || CardsProps::props().build());
        let first_a = engine.rect("first-a").expect("laid out");
        let first_b = engine.rect("first-b").expect("laid out");
        let second_b = engine.rect("second-b").expect("laid out");
        assert_eq!(first_a.x, 0.0);
        assert_eq!(first_b.x, 60.0, "the widest first column is 60, not 20");
        assert_eq!(
            second_b.x, first_b.x,
            "both rows agree on where the second column starts"
        );
    }

    /// The word is physical: a box that names the axis it does not stack on says so, and keeps its
    /// own bands rather than being reinterpreted onto the other axis.
    #[test]
    fn the_wrong_axis_is_reported_and_ignored() {
        let engine = engine("misnamed", || MisnamedProps::props().build());
        assert_eq!(
            top(&engine, "wrong-button"),
            20.0,
            "the misnamed card kept its own bands"
        );
        assert_eq!(
            top(&engine, "right-button"),
            80.0,
            "and the group of one left the other card to its own 80 px title"
        );
        assert!(
            incidents()
                .iter()
                .any(|incident| incident.message.contains("this box does not stack along")),
            "the refusal names the axis: {:?}",
            incidents()
        );
    }
}
