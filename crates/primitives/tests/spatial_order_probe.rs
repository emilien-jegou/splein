// Responsibility: End-to-end proof that absolute children are placed by what they read, and that a loop is withheld and reported rather than left a frame behind.

//! Flow is placed before the absolute bucket, so a coordinate that reads a flow box is answered by
//! the ordinary pass. Two absolute children are the interesting case: whichever is placed first, the
//! other one's reading is either this frame's geometry or the last frame's. So the bucket is walked in
//! dependency order (`layout/placement_order.rs`), and a box already on the path closes a loop: it is
//! not placed for that pass and one incident names it. Nothing is iterative, and nothing depends on
//! the previous frame.
//!
//! Incidents are read through `engine.incidents()`, which filters on the engine's own run id — the
//! frame enters that run itself (`engine/frame.rs`), so a test needs no attribution of its own and two
//! cases in this binary cannot read each other's reports.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::Incident;
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;
    use riode_core::dsl::flip::use_ref;

    /// The follower is declared **first** — the case declaration order gets wrong.
    ///
    /// Nothing about the source says the target is placed before it, so only the walk can make the
    /// reading land on this frame's geometry.
    #[component]
    pub fn Forward() -> impl IntoElement {
        let target = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="follower" absolute left={target.right()} top=0.0 w=10.0 h=10.0 />
                <g key="target" absolute left=0.0 top=0.0 w=40.0 h=20.0 bind-ref={target.clone()} />
            </g>
        }
    }

    /// Two boxes reading each other: no order satisfies both, so neither is placed.
    #[component]
    pub fn Loop() -> impl IntoElement {
        let first = use_ref();
        let second = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="first" absolute left={second.right()} top=0.0 w=10.0 h=10.0 bind-ref={first.clone()} />
                <g key="second" absolute left={first.right()} top=0.0 w=10.0 h=10.0 bind-ref={second.clone()} />
            </g>
        }
    }

    /// A diamond is not a loop: one box reads two, and neither of those reads anything.
    #[component]
    pub fn Diamond() -> impl IntoElement {
        let left = use_ref();
        let below = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="third" absolute left={left.right()} top={below.bottom()} w=10.0 h=10.0 />
                <g key="left" absolute left=0.0 top=0.0 w=40.0 h=20.0 bind-ref={left.clone()} />
                <g key="below" absolute left=0.0 top=60.0 w=20.0 h=10.0 bind-ref={below.clone()} />
            </g>
        }
    }
}

const HOST: (u32, u32) = (400, 200);

/// Builds the host, lays it out for `frames` frames, and returns the engine.
fn laid_out(root: fn() -> Element, frames: usize) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("order", root);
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

/// The placement-cycle incidents that name `box_name`, as this engine filed them.
///
/// `headline()` is the kind and the site; the sentence an author reads is `message`.
fn cycles(engine: &Engine, box_name: &str) -> Vec<Incident> {
    engine
        .incidents()
        .into_iter()
        .filter(|filed| filed.message.contains("cycle") && filed.message.contains(box_name))
        .collect()
}

#[test]
fn a_follower_declared_first_lands_on_the_box_it_names() {
    // 40 is the target's right edge, and the follower is placed *after* it despite being written
    // first — which is the whole point of the walk.
    let engine = laid_out(|| probe::ForwardProps::props().build(), 1);
    assert_eq!(rect(&engine, "follower").x, 40.0);
    assert!(
        cycles(&engine, "follower").is_empty(),
        "one dependency is not a loop, so nothing is filed"
    );
}

#[test]
fn a_loop_withholds_both_boxes_and_files_one_incident() {
    // Neither box has an order that satisfies both readings, so neither is placed: they keep the
    // geometry they had — zero, since they never landed — and the pass is finite rather than drifting.
    let engine = laid_out(|| probe::LoopProps::props().build(), 2);
    let filed = cycles(&engine, "first");
    assert_eq!(
        filed.len(),
        1,
        "a loop is one incident, not one per box and not one per frame"
    );
    assert!(
        filed[0].message.contains("second"),
        "the incident names both boxes: {}",
        filed[0].message
    );
    assert_eq!(rect(&engine, "first").width, 0.0);
    assert_eq!(rect(&engine, "second").width, 0.0);
}

#[test]
fn a_looped_pass_is_the_same_frame_twice() {
    // The failure this replaces was a one-frame-at-a-time drift: the boxes moving forever, looking
    // like a sluggish animation instead of a bug. A second pass must land where the first one did,
    // which is what "withheld" buys.
    let once = laid_out(|| probe::LoopProps::props().build(), 1);
    let twice = laid_out(|| probe::LoopProps::props().build(), 2);
    for key in ["first", "second"] {
        assert_eq!(rect(&once, key), rect(&twice, key), "`{key}` did not move");
    }
}

#[test]
fn a_diamond_resolves_without_an_incident() {
    // One box reading two, neither of which reads anything: ordered, not looped. 40 is `left`'s right
    // edge and 70 is `below`'s bottom edge, whose own top is 60.
    let engine = laid_out(|| probe::DiamondProps::props().build(), 1);
    let third = rect(&engine, "third");
    assert_eq!((third.x, third.y), (40.0, 70.0));
    assert!(cycles(&engine, "third").is_empty());
}
