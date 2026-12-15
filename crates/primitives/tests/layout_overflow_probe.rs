// Responsibility: Proof that a container's stated tracks are a contract — an empty track keeps its
// space, and a child past the last stated track is reported rather than given a track nobody asked
// for.

//! Three facts, one rule: the tracks a container *states* are the tracks it owns.
//!
//! - Past the last stated cross track a child still exists — a box cannot simply vanish — so it is
//!   laid out on a line the container never allocated, and the pass records how many children that
//!   happened to. That count is *layout* overflow, and it is one of four separate facts
//!   (`layout/report.rs`): `clip` crops, `<scroll>` makes a viewport, painting overflow is geometry.
//! - A stated track exists even when no child landed in it. Without that floor a `rows=3` grid with
//!   two children would behave like a two-track grid, and every `content=` distribution would move
//!   the moment a child was removed.
//! - `pack="dense"` may move a child back into an earlier hole, which changes visual order against
//!   declaration order. Focus and the accessibility tree keep declaration order, so the divergence
//!   is filed rather than left to be discovered from a focus ring landing somewhere unexpected.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::Incident;
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Three rows stated, ten children: the last one has nowhere to go.
    #[component]
    fn Bounded() -> impl IntoElement {
        view! {
            <row key={"bounded"} w=300.0 cols=3 rows="100pt | 100pt | 100pt" gap=0.0>
                <g key={"b0"} h=10.0 />
                <g key={"b1"} h=10.0 />
                <g key={"b2"} h=10.0 />
                <g key={"b3"} h=10.0 />
                <g key={"b4"} h=10.0 />
                <g key={"b5"} h=10.0 />
                <g key={"b6"} h=10.0 />
                <g key={"b7"} h=10.0 />
                <g key={"b8"} h=10.0 />
                <g key={"b9"} h=10.0 />
            </row>
        }
    }

    /// The same ten children with only the columns stated: every line past the first is implicit.
    #[component]
    fn Unbounded() -> impl IntoElement {
        view! {
            <row key={"unbounded"} w=300.0 cols=3 gap=0.0>
                <g key={"u0"} h=10.0 />
                <g key={"u1"} h=10.0 />
                <g key={"u2"} h=10.0 />
                <g key={"u3"} h=10.0 />
                <g key={"u4"} h=10.0 />
                <g key={"u5"} h=10.0 />
                <g key={"u6"} h=10.0 />
                <g key={"u7"} h=10.0 />
                <g key={"u8"} h=10.0 />
                <g key={"u9"} h=10.0 />
            </row>
        }
    }

    /// Three stated rows, two children: the third row is empty and still owns its space.
    #[component]
    fn Hole() -> impl IntoElement {
        view! {
            <row
                key={"hole"}
                w=300.0
                cols=1
                rows="60pt | 60pt | 60pt"
                content="between"
                gap=0.0
            >
                <g key={"h0"} h=10.0 />
                <g key={"h1"} h=10.0 />
            </row>
        }
    }

    /// The wide children leave cells free on the first line; `dense` sends the narrow one back.
    #[component]
    fn Dense() -> impl IntoElement {
        view! {
            <row key={"dense"} w=300.0 cols=3 pack="dense" gap=0.0>
                <g key={"wide-a"} span=(2, 1) h=10.0 />
                <g key={"wide-b"} span=(2, 1) h=10.0 />
                <g key={"small"} span=(1, 1) h=10.0 />
            </row>
        }
    }
}

/// Builds a host, lays it out once, and returns the engine.
///
/// The window is the container's size here: a root flow fills the window it is given, so the window
/// is what says how much cross extent a stated `rows=` divides.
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

/// The incidents this engine filed whose message contains `needle`.
fn filed(engine: &Engine, needle: &str) -> Vec<Incident> {
    engine
        .incidents()
        .into_iter()
        .filter(|incident| incident.message.contains(needle))
        .collect()
}

#[test]
fn an_empty_stated_row_still_owns_its_space() {
    let engine = engine("hole-host", || probe::HoleProps::props().build(), 300, 300);
    // Three 60-tall rows inside a 300-tall window leave 120 for `content=between` to distribute as
    // two gaps, so the rows start at 0, 120 and 240. Only the first two are occupied; the third is
    // empty and still counted, which is why the second child sits at 120 and not at 180.
    assert_eq!(inside(&engine, "hole", "h0"), (0.0, 0.0, 300.0, 10.0));
    assert_eq!(inside(&engine, "hole", "h1"), (0.0, 120.0, 300.0, 10.0));
    assert!(
        filed(&engine, "layout overflow").is_empty(),
        "an empty track is not an overflow"
    );
}

#[test]
fn a_child_past_the_last_stated_row_lands_outside_and_is_reported() {
    let engine = engine(
        "bounded-host",
        || probe::BoundedProps::props().build(),
        300,
        400,
    );
    // Nine cells filled: the tenth takes a fourth line, which the container never stated. It sits
    // below the box rather than stretching a stated row to make room for it.
    assert_eq!(
        inside(&engine, "bounded", "b8"),
        (200.0, 200.0, 100.0, 10.0)
    );
    assert_eq!(inside(&engine, "bounded", "b9"), (0.0, 300.0, 100.0, 10.0));
    let reported = filed(&engine, "layout overflow");
    assert_eq!(
        reported.len(),
        1,
        "one container overflows once, not once per child: {reported:?}"
    );
    assert!(
        reported[0].message.contains("1 child"),
        "the incident counts what is past the tracks: {}",
        reported[0].message
    );
}

#[test]
fn without_a_stated_cross_list_the_fourth_line_is_implicit_and_not_overflow() {
    let engine = engine(
        "unbounded-host",
        || probe::UnboundedProps::props().build(),
        300,
        400,
    );
    assert_eq!(inside(&engine, "unbounded", "u9"), (0.0, 30.0, 100.0, 10.0));
    assert!(
        filed(&engine, "layout overflow").is_empty(),
        "a container that stated no cross tracks owns every line it needs"
    );
}

#[test]
fn a_dense_pack_that_reorders_children_says_so() {
    let engine = engine(
        "dense-host",
        || probe::DenseProps::props().build(),
        300,
        300,
    );
    // The second wide child cannot fit on the first line, so it opens the second one and leaves the
    // third cell of the first line free. `dense` sends the narrow child back into it.
    assert_eq!(inside(&engine, "dense", "wide-a"), (0.0, 0.0, 200.0, 10.0));
    assert_eq!(inside(&engine, "dense", "wide-b"), (0.0, 10.0, 200.0, 10.0));
    assert_eq!(
        inside(&engine, "dense", "small"),
        (200.0, 0.0, 100.0, 10.0),
        "`dense` goes back for the cell the wide child left"
    );
    let reported = filed(&engine, "different order");
    assert_eq!(
        reported.len(),
        1,
        "a shifted visual order is a fact worth reporting: {reported:?}"
    );
}
