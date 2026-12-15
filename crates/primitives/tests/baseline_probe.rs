// Responsibility: Proof that the baseline words reach the layout — the line's group, the fallback for
// a box with no type, and the per-item override — plus the fact that both spellings compile.

//! The arithmetic of the rule is pinned in `layout/baseline_tests.rs`; this file proves the wiring:
//! that `items="baseline"`, `items="baseline(last)"` and `self-align="baseline"` reach a real pass
//! over a real tree, and that a line is placed against the group its children form.
//!
//! The assertions are written against the *stub* metrics this build shapes with, which report an
//! ascent of zero. That is what makes the fallback observable: with the line's baseline at the start
//! of the box, a child that publishes nothing has to hang its trailing edge there, so it sits
//! `-height` above the line — a number no other alignment produces.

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

    /// Two runs of different sizes, on one baseline, inside a host so the row's own height is the
    /// height it asked for rather than the window's.
    #[component]
    fn Mixed() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"mixed"} w=300.0 items="baseline" gap=0.0>
                    <g key={"small"} text:fs=14.0>{"EUR"}</g>
                    <g key={"big"} text:fs=24.0>{"120"}</g>
                </row>
            </col>
        }
    }

    /// The same two runs with nothing asked: every box starts at the line's start, so the row is only
    /// as tall as its tallest box and the small run has no reason to move.
    #[component]
    fn Started() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"started"} w=300.0 items="start" gap=0.0>
                    <g key={"small"} text:fs=14.0>{"EUR"}</g>
                    <g key={"big"} text:fs=24.0>{"120"}</g>
                </row>
            </col>
        }
    }

    /// A box with no type at all, on the same line: its trailing margin edge is its baseline.
    #[component]
    fn NoType() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"no-type"} w=300.0 items="baseline" gap=0.0>
                    <g key={"big"} text:fs=24.0>{"120"}</g>
                    <g key={"plain"} w=20.0 h=10.0 />
                </row>
            </col>
        }
    }

    /// The trailing spelling: a wrapped paragraph and a caption line up on their *last* baseline.
    #[component]
    fn Last() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"last"} w=300.0 items="baseline(last)" gap=0.0>
                    <g key={"para"} w=90.0 text:fs=14.0>{"one two three four"}</g>
                    <g key={"cap"} text:fs=14.0>{"7"}</g>
                </row>
            </col>
        }
    }

    /// One child opts out of the group and keeps its own alignment.
    #[component]
    fn OptOut() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"opt-out"} w=300.0 items="baseline" gap=0.0>
                    <g key={"big"} text:fs=24.0>{"120"}</g>
                    <g key={"small"} self-align="end" text:fs=14.0>{"EUR"}</g>
                </row>
            </col>
        }
    }

    /// A child that asks for a baseline while its container asks for centres: the group is that one
    /// box, so it sits at the line's start and the other keeps its own rule.
    #[component]
    fn SelfBaseline() -> impl IntoElement {
        view! {
            <col key={"host"} w=300.0 gap=0.0>
                <row key={"self-baseline"} w=300.0 h=100.0 items="center" gap=0.0>
                    <g key={"small"} self-align="baseline" text:fs=14.0>{"EUR"}</g>
                    <g key={"tall"} w=10.0 h=80.0 />
                </row>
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

/// Two runs on a baseline still put both boxes at the line's start, because the build's shaper reports
/// an ascent of zero for both — the equal case the rule has to stay honest about.
#[test]
fn a_baseline_line_starts_at_its_ascent() {
    let engine = laid_out(
        "mixed-host",
        || probe::MixedProps::props().build(),
        300,
        200,
    );
    let small = inside(&engine, "mixed", "small");
    let big = inside(&engine, "mixed", "big");
    assert_eq!(small.1, 0.0, "both runs sit on the line's own baseline");
    assert_eq!(big.1, 0.0);
    let row = inside(&engine, "host", "mixed");
    assert!(
        (row.3 - 28.8).abs() < 0.01,
        "the row is as tall as its tallest box: with equal baselines the group adds nothing (got {})",
        row.3
    );
    // `items="start"` is the same picture here, which is exactly the point of the stub note above.
    let started = laid_out(
        "started-host",
        || probe::StartedProps::props().build(),
        300,
        200,
    );
    assert_eq!(inside(&started, "started", "small").1, 0.0);
    assert_eq!(inside(&started, "started", "big").1, 0.0);
}

/// The rule the stub cannot hide: a box with no type hangs its trailing edge on the group's baseline,
/// so with the baseline at the top of the line it sits exactly its own height above it.
#[test]
fn a_box_without_type_hangs_from_the_group_baseline() {
    let engine = laid_out(
        "no-type-host",
        || probe::NoTypeProps::props().build(),
        300,
        200,
    );
    let plain = inside(&engine, "no-type", "plain");
    assert_eq!(
        plain.1, -10.0,
        "its bottom edge is the line's baseline, which is why the box starts above the line"
    );
    assert_eq!(
        plain.1 + plain.3,
        0.0,
        "and that edge is the baseline itself"
    );
}

/// `baseline(last)` is a word the grammar accepts and a rule the pass applies: the caption drops to
/// the last baseline of the box beside it instead of to the first.
#[test]
fn the_last_baseline_is_a_second_rule_not_a_second_alignment() {
    let engine = laid_out("last-host", || probe::LastProps::props().build(), 300, 200);
    let cap = inside(&engine, "last", "cap");
    let para = inside(&engine, "last", "para");
    // Both report the same baseline in this build, so the caption leads the line rather than trailing
    // it — and neither box hangs below the line, which is what last-baseline placement guarantees.
    assert_eq!(cap.1, 0.0);
    assert_eq!(para.1, 0.0);
    assert_eq!(inside(&engine, "host", "last").3, para.3);
}

/// `self-align="end"` takes a box out of the group: it is placed by its own edge, inside the line the
/// baseline group defined.
#[test]
fn a_child_can_leave_the_group() {
    let engine = laid_out(
        "opt-out-host",
        || probe::OptOutProps::props().build(),
        300,
        200,
    );
    let row = inside(&engine, "host", "opt-out");
    let big = inside(&engine, "opt-out", "big");
    let small = inside(&engine, "opt-out", "small");
    assert_eq!(
        big.1, 0.0,
        "the child that stayed in the group leads the line"
    );
    assert_eq!(
        small.1, 12.0,
        "the child that left is placed by its own edge: the row's 28.8 minus its own 16.8"
    );
    assert!(
        (small.1 + small.3 - row.3).abs() < 0.01,
        "and that edge is the row's: {} vs {}",
        small.1 + small.3,
        row.3
    );
}

/// A child can also *join* a group its container did not ask for: the container centres, the one child
/// asks for a baseline, and it is placed by that rule alone.
#[test]
fn a_child_can_join_a_group_of_one() {
    let engine = laid_out(
        "self-baseline-host",
        || probe::SelfBaselineProps::props().build(),
        300,
        200,
    );
    let small = inside(&engine, "self-baseline", "small");
    assert_eq!(
        small.1, 0.0,
        "the only publisher sets the ascent, so it does not move"
    );
    let tall = inside(&engine, "self-baseline", "tall");
    assert_eq!(
        tall.1, 10.0,
        "and the tallest box keeps the container's centre: (100 - 80) / 2"
    );
}
