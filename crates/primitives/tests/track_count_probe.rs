// Responsibility: Proof that a number's meaning is decided by whether it was quoted — `cols=3` is
// three tracks, `cols="3pt"` is one 3 px track, and both are the same number.

//! The trap this closes, and it is the first grid an author writes: the count sugar used to apply to
//! the *whole* string, so `cols="200pt"` — which reads like one 200 px column — was two hundred columns.
//!
//! Two doors, one number:
//!
//! - An **unquoted integer literal** is a count. It never reaches the track grammar at all: the
//!   attribute lowers to `cols(impl Into<TrackList>)`, and an integer reaches `TrackList::from(u32)`.
//! - A **string** is a track expression. Every bare number inside one is a length in px, exactly as
//!   `w="200pt"` is, because inside an expression there is no place for a count to mean anything.
//!
//! So `cols="3pt"` is a 3 px track: a silly layout, and a consistent one. Consistency is the point —
//! the meaning of a number does not change with the shape of the value it sits in, and the reading an
//! author guesses is the reading they get.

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

    /// The literal: three equally weighted tracks inside the 600 px the row was given.
    #[component]
    fn Count() -> impl IntoElement {
        view! {
            <row key={"count"} w=600.0 cols=3 gap=0.0>
                <g key={"a"} h=10.0 />
                <g key={"b"} h=10.0 />
                <g key={"c"} h=10.0 />
            </row>
        }
    }

    /// The string: one track, 200 px wide, in the same 600.
    #[component]
    fn Width() -> impl IntoElement {
        view! {
            <row key={"width"} w=600.0 cols="200pt" gap=0.0>
                <g key={"a"} h=10.0 />
                <g key={"b"} h=10.0 />
            </row>
        }
    }

    /// The quoted count: a 3 px track, which is what that string always meant once the number inside
    /// an expression became a length.
    #[component]
    fn Quoted() -> impl IntoElement {
        view! {
            <row key={"quoted"} w=600.0 cols="3pt" gap=0.0>
                <g key={"a"} h=10.0 />
            </row>
        }
    }

    /// A stated track beside a weighted one: a number in an expression is a length, whatever else the
    /// list holds.
    #[component]
    fn Mixed() -> impl IntoElement {
        view! {
            <row key={"mixed"} w=600.0 cols="200pt | fill" gap=0.0>
                <g key={"a"} h=10.0 />
                <g key={"b"} h=10.0 />
            </row>
        }
    }

    /// The count on the other axis, where a track list sizes the bands.
    #[component]
    fn Bands() -> impl IntoElement {
        view! {
            <col key={"bands"} w=200.0 h=300.0 rows=3 gap=0.0>
                <g key={"a"} w=10.0 />
                <g key={"b"} w=10.0 />
                <g key={"c"} w=10.0 />
            </col>
        }
    }
}

/// Builds a host, lays it out once, and returns the engine.
fn laid_out(key: &'static str, props: fn() -> Element, w: u32, h: u32) -> Engine {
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
fn an_unquoted_number_is_a_count() {
    let engine = laid_out(
        "count-host",
        || probe::CountProps::props().build(),
        600,
        200,
    );
    assert_eq!(inside(&engine, "count", "a"), (0.0, 0.0, 200.0, 10.0));
    assert_eq!(inside(&engine, "count", "c"), (400.0, 0.0, 200.0, 10.0));
}

#[test]
fn a_quoted_number_is_a_length() {
    let engine = laid_out(
        "width-host",
        || probe::WidthProps::props().build(),
        600,
        200,
    );
    // One track of 200 px, and the second box has nowhere to go but the next line.
    assert_eq!(inside(&engine, "width", "a"), (0.0, 0.0, 200.0, 10.0));
    assert_eq!(inside(&engine, "width", "b"), (0.0, 10.0, 200.0, 10.0));
}

/// The string that used to be the trap: `"3"` is a length like any other, and no count is implied.
#[test]
fn the_quoted_count_is_a_three_pixel_track() {
    let engine = laid_out(
        "quoted-host",
        || probe::QuotedProps::props().build(),
        600,
        200,
    );
    assert_eq!(inside(&engine, "quoted", "a"), (0.0, 0.0, 3.0, 10.0));
}

#[test]
fn a_list_mixes_the_two_readings_without_ambiguity() {
    let engine = laid_out(
        "mixed-host",
        || probe::MixedProps::props().build(),
        600,
        200,
    );
    assert_eq!(inside(&engine, "mixed", "a"), (0.0, 0.0, 200.0, 10.0));
    assert_eq!(
        inside(&engine, "mixed", "b"),
        (200.0, 0.0, 400.0, 10.0),
        "the weighted track takes what the stated one left"
    );
}

#[test]
fn the_count_is_a_count_on_the_other_axis_too() {
    let engine = laid_out(
        "bands-host",
        || probe::BandsProps::props().build(),
        200,
        300,
    );
    assert_eq!(inside(&engine, "bands", "a"), (0.0, 0.0, 10.0, 100.0));
    assert_eq!(inside(&engine, "bands", "c"), (0.0, 200.0, 10.0, 100.0));
}
