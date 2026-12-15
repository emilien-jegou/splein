// Responsibility: End-to-end proof of the six inset coordinates on a positioned box, and of the
// per-axis precedence that lets `anchor` keep the axis no inset states.

//! `left`/`right`/`top`/`bottom` put one of the box's *own* edges on a coordinate; two on one axis
//! derive the extent between them; `center-x`/`center-y` put the box's middle there. `anchor` stays
//! the default per axis, so `anchor="bottom-right" top=10` means "bottom-right across, ten from the
//! top" — a specific coordinate beating a default alignment, the way `self-align` beats `items`.
//!
//! Every case is measured against a 400×200 host so each number is checkable by eye.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;
    use riode_core::dsl::flip::use_ref;

    /// One 100×20 absolute box at `left=40`: an edge, not a centre and not an offset from a corner.
    #[component]
    pub fn OnlyBoxed() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g key="box" w=100.0 h=20.0 absolute left=40.0 />
            </g>
        }
    }

    /// Two edges per axis and no stated size: the box spans the coordinates it names.
    #[component]
    pub fn Spread() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g key="box" absolute left=10.0 right=90.0 top=20.0 bottom=60.0 />
            </g>
        }
    }

    /// A centre coordinate, which is the word that exists because a `w="fill"` box cannot compute
    /// its own centre in the author's head.
    #[component]
    pub fn Centred() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g key="box" absolute center-x=200.0 w=100.0 h=20.0 />
            </g>
        }
    }

    /// An anchor across and an inset down: the two compose because they answer different axes.
    #[component]
    pub fn DockedAcross() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g key="box" absolute anchor="bottom-right" top=10.0 w=100.0 h=20.0 />
            </g>
        }
    }

    /// The control: an anchor alone, which the ladder must leave exactly as it was.
    #[component]
    pub fn AnchorOnly() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g key="box" absolute anchor="bottom-right" w=100.0 h=20.0 />
            </g>
        }
    }

    /// A coordinate that follows a sibling: the target's right edge, read through a handle.
    #[component]
    pub fn Follower() -> impl IntoElement {
        let target = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="target" w=40.0 h=20.0 bind-ref={target.clone()} />
                <g key="follower" absolute left={target.right()} w=10.0 h=10.0 />
            </g>
        }
    }
}

const HOST: (u32, u32) = (400, 200);

/// Builds the host, lays it out, and returns the engine so a case can read the boxes by key.
fn layout(root: fn() -> Element) -> Engine {
    laid_out(root, 1)
}

/// The same, with the frame count stated: one frame is enough for every case here, so a case that
/// needs a second one is a case that read something stale.
fn laid_out(root: fn() -> Element, frames: usize) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("insets", root);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(HOST.0)
        .height(HOST.1)
        .call();
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..frames {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    engine
}

/// The rect of one keyed box, or a panic naming the key.
fn rect(engine: &Engine, key: &'static str) -> ResolvedRect {
    engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
}

#[test]
fn one_inset_places_the_edge_and_keeps_the_stated_size() {
    // A stated width survives one coordinate, because one coordinate does not determine an extent.
    let engine = layout(|| probe::OnlyBoxedProps::props().build());
    let boxed = rect(&engine, "box");
    assert_eq!((boxed.x, boxed.y), (40.0, 0.0));
    assert_eq!((boxed.width, boxed.height), (100.0, 20.0));
}

#[test]
fn two_edges_on_one_axis_span_the_coordinates_they_name() {
    // `right=90` is a *coordinate* — the box's trailing edge sits at 90 in the parent's space — so
    // the extent is the distance between the two stated edges, 80. That is what makes the pair
    // read the same way a followed reading does: `left={start.right()} right={end.left()}` states
    // two coordinates and gets the span between them, with no parent extent in the arithmetic.
    let engine = layout(|| probe::SpreadProps::props().build());
    let boxed = rect(&engine, "box");
    assert_eq!((boxed.x, boxed.y), (10.0, 20.0));
    assert_eq!((boxed.width, boxed.height), (80.0, 40.0));
}

#[test]
fn a_centre_coordinate_centres_a_box_whose_size_it_knows() {
    // 200 is the middle of the box, so the leading edge lands 50 px before it.
    let engine = layout(|| probe::CentredProps::props().build());
    assert_eq!(rect(&engine, "box").x, 150.0);
}

#[test]
fn an_inset_wins_its_own_axis_and_anchor_keeps_the_other() {
    // The precedence that removes the need for a conflict rule — and the reason `anchor` needed no
    // companion prop for a point: the inset's name is the edge it moves.
    let engine = layout(|| probe::DockedAcrossProps::props().build());
    let boxed = rect(&engine, "box");
    assert_eq!(
        boxed.x, 300.0,
        "`anchor` still supplies the horizontal answer"
    );
    assert_eq!(
        boxed.y, 10.0,
        "the stated `top` beats the anchor's vertical answer"
    );
}

#[test]
fn a_box_with_no_inset_lands_exactly_where_it_did_before() {
    // The regression that matters most: the ladder is additive, so `anchor` alone is unchanged.
    let engine = layout(|| probe::AnchorOnlyProps::props().build());
    let boxed = rect(&engine, "box");
    assert_eq!((boxed.x, boxed.y), (300.0, 180.0));
}

#[test]
fn a_coordinate_that_follows_a_box_reads_it_in_the_same_pass() {
    // The target's right edge is 40 in the host's own coordinates, so the follower starts there —
    // in the very frame both boxes are first laid out. Flow children are placed before the absolute
    // ones (`place_absolute` runs last) and `Insets::anchors_in` reads the tree being placed rather
    // than the snapshot, which `publish_geometry` only fills after the pass.
    let engine = laid_out(|| probe::FollowerProps::props().build(), 1);
    assert_eq!(
        rect(&engine, "follower").x,
        40.0,
        "40 is the target's right edge in the host's space"
    );
}
