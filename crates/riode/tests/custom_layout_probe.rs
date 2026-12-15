// Responsibility: Gate that an app-defined arrangement is a layout — three children on a circle, and one arranged by its siblings' sizes.

//! `own-elements.md` p1: the tree has no node kind that both holds children and decides where they go,
//! so "free-form layout" meant "the app draws its own shapes". This is that node kind, and it is proven
//! the way the leaf door was — from *outside* the crates. One `use riode::prelude::*;`, no
//! `riode_primitives`, no `riode_core` internals: an application writes a rule, states it on a box, and
//! the solver places the children.
//!
//! Two facts are what make this a layout rather than a suggestion, and each has a probe:
//!
//! - **The rects are the ones drawn.** A rule that returns a rect nobody reads is a rule with no effect,
//!   so every assertion here reads the *laid-out* box, not the value the rule returned.
//! - **The children are measured first.** An arrangement that cannot see how big its children are can
//!   only be a grid of equal cells, which the engine already has. `Stair` reads each child's own size and
//!   the positions it computes are only right if the measurement arrived.

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::{Arranger, ChildBox, ResolvedRect, Room};
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;

/// `n` children evenly around a circle of `radius`, each centred on its point.
///
/// The canonical case the roadmap names: a radial menu is not a flow, and expressing it as tracks means
/// the app computes the same trigonometry in a `view!` body — which is what a layout is for.
struct Circle {
    radius: f32,
}

impl Arranger for Circle {
    fn name(&self) -> &'static str {
        "circle"
    }

    fn measure(&self, _room: Room, children: &[ChildBox]) -> Room {
        let widest = children
            .iter()
            .map(|child| child.outer().width)
            .fold(0.0_f32, f32::max);
        let side = widest + self.radius * 2.0;
        Room::new(side, side)
    }

    fn arrange(&self, room: Room, children: &[ChildBox]) -> Vec<ResolvedRect> {
        let (centre_x, centre_y) = (room.width * 0.5, room.height * 0.5);
        let step = std::f32::consts::TAU / children.len().max(1) as f32;
        children
            .iter()
            .enumerate()
            .map(|(index, child)| {
                // Starting at twelve o'clock, clockwise: the order a radial menu is read in.
                let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * step;
                let outer = child.outer();
                ResolvedRect::builder()
                    .x(centre_x + self.radius * angle.cos() - outer.width * 0.5)
                    .y(centre_y + self.radius * angle.sin() - outer.height * 0.5)
                    .width(outer.width)
                    .height(outer.height)
                    .build()
            })
            .collect()
    }
}

/// Children stacked left to right, each at the previous one's *measured* outer width.
///
/// The second half of the contract: if `ChildBox` were empty, or sized wrong, every child would land at
/// the same x and the assertion below would read one position three times.
struct Stair;

impl Arranger for Stair {
    fn name(&self) -> &'static str {
        "stair"
    }

    fn arrange(&self, _room: Room, children: &[ChildBox]) -> Vec<ResolvedRect> {
        let mut cursor = 0.0_f32;
        children
            .iter()
            .map(|child| {
                let outer = child.outer();
                let rect = ResolvedRect::builder()
                    .x(cursor)
                    .y(0.0)
                    .width(outer.width)
                    .height(outer.height)
                    .build();
                cursor += outer.width;
                rect
            })
            .collect()
    }
}

/// Places one child and drops the rest — a rule that shows a subset, which must not panic the frame.
struct FirstOnly;

impl Arranger for FirstOnly {
    fn name(&self) -> &'static str {
        "first-only"
    }

    fn arrange(&self, _room: Room, children: &[ChildBox]) -> Vec<ResolvedRect> {
        children
            .first()
            .map(|child| {
                ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(child.outer().width)
                    .height(child.outer().height)
                    .build()
            })
            .into_iter()
            .collect()
    }
}

/// Lays out one view at `w`×`h` and runs one frame.
fn laid_out(size: (u32, u32), build: impl FnOnce() -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", build);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(size.0)
        .height(size.1)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The laid-out rect of one keyed box, or a panic naming the key.
fn rect(engine: &Engine, key: &'static str) -> ResolvedRect {
    engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
}

#[test]
fn three_children_land_on_a_circle() {
    let engine = laid_out((300, 300), || {
        view! {
            <g key="ring" w=300.0 h=300.0 arrange={Circle { radius: 100.0 }}>
                <g key="a" w=40.0 h=40.0 />
                <g key="b" w=40.0 h=40.0 />
                <g key="c" w=40.0 h=40.0 />
            </g>
        }
        .into_element()
    });
    // Centre 150,150; radius 100; centres at twelve, four and eight o'clock.
    let expected = [
        ("a", (130.0, 30.0)),
        ("b", (216.6, 180.0)),
        ("c", (43.4, 180.0)),
    ];
    for (key, (x, y)) in expected {
        let at = rect(&engine, key);
        assert!(
            (at.x - x).abs() < 0.6 && (at.y - y).abs() < 0.6,
            "`{key}` should sit at ({x}, {y}) on the circle; it was laid out at ({}, {})",
            at.x,
            at.y
        );
        assert_eq!(
            (at.width, at.height),
            (40.0, 40.0),
            "`{key}` keeps its own size"
        );
    }
}

#[test]
fn a_child_is_placed_at_the_size_its_siblings_measured() {
    let engine = laid_out((400, 120), || {
        view! {
            <g key="stair" w=400.0 h=120.0 arrange={Stair}>
                <g key="one" w=40.0 h=10.0 />
                <g key="two" w=60.0 h=20.0 />
                <g key="three" w=20.0 h=30.0 />
            </g>
        }
        .into_element()
    });
    assert_eq!(rect(&engine, "one").x, 0.0);
    assert_eq!(
        rect(&engine, "two").x,
        40.0,
        "the second box starts where the first one's *measured* width ended"
    );
    assert_eq!(rect(&engine, "three").x, 100.0, "40 + 60");
}

#[test]
fn the_flow_vocabulary_is_replaced_not_combined() {
    // `gap=100` and `justify="end"` are the flow's; a box with a rule has no flow to state them on.
    let engine = laid_out((400, 100), || {
        view! {
            <row key="host" w=400.0 h=100.0 gap=100.0 justify="end" arrange={Stair}>
                <g key="one" w=40.0 h=10.0 />
                <g key="two" w=40.0 h=10.0 />
            </row>
        }
        .into_element()
    });
    assert_eq!(
        rect(&engine, "one").x,
        0.0,
        "no distribution moves a rule's children"
    );
    assert_eq!(rect(&engine, "two").x, 40.0, "and no gap separates them");
}

#[test]
fn the_container_takes_the_room_its_rule_asks_for() {
    // No `w`/`h` stated: the container is sized by what the children measure to, through the rule.
    let engine = laid_out((400, 400), || {
        view! {
            <col key="host" w=400.0 h=400.0>
                <g key="ring" arrange={Circle { radius: 50.0 }}>
                    <g key="a" w=40.0 h=40.0 />
                    <g key="b" w=40.0 h=40.0 />
                </g>
            </col>
        }
        .into_element()
    });
    let ring = rect(&engine, "ring");
    assert_eq!(
        (ring.width, ring.height),
        (140.0, 140.0),
        "the widest child plus the circle's diameter, not a flow's sum"
    );
}

#[test]
fn a_rule_that_names_fewer_children_is_not_a_failure() {
    let engine = laid_out((200, 200), || {
        view! {
            <g key="host" w=200.0 h=200.0 arrange={FirstOnly}>
                <g key="shown" w=30.0 h=30.0 />
                <g key="hidden" w=30.0 h=30.0 />
            </g>
        }
        .into_element()
    });
    assert_eq!(rect(&engine, "shown").x, 0.0);
    let hidden = rect(&engine, "hidden");
    assert_eq!(
        (hidden.x, hidden.y, hidden.width, hidden.height),
        (0.0, 0.0, 0.0, 0.0),
        "a child the rule did not name is placed empty, not left with a stale rect"
    );
}

#[test]
fn padding_shifts_the_whole_arrangement_and_not_its_arithmetic() {
    let engine = laid_out((300, 300), || {
        view! {
            <g key="ring" w=300.0 h=300.0 p=20.0 arrange={Circle { radius: 100.0 }}>
                <g key="a" w=40.0 h=40.0 />
                <g key="b" w=40.0 h=40.0 />
                <g key="c" w=40.0 h=40.0 />
                <g key="d" w=40.0 h=40.0 />
            </g>
        }
        .into_element()
    });
    // The content box is 260×260 at (20, 20), so its centre is (150, 150) — the same centre, because the
    // padding is symmetric — and every child is offset by the padding once, not twice.
    let first = rect(&engine, "a");
    assert!(
        (first.x - 130.0).abs() < 0.6 && (first.y - 30.0).abs() < 0.6,
        "twelve o'clock on a 100-radius circle inside a 20-padded box: got ({}, {})",
        first.x,
        first.y
    );
}
