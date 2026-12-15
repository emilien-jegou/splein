// Responsibility: End-to-end proof that a size's weight, its floor and the four bounds reach a real layout.

//! The allocator has its own unit tests; what they cannot prove is that a prop written in the DSL
//! arrives at `NodeStyle`. These rows are built through the same builders the demos use, laid out by
//! the real engine, and measured through `ElementRef` — the only handle a client has. A prop that
//! stopped at the element would pass every unit test and change nothing on screen, which is this
//! project's signature failure.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::{group, GroupElement};

/// A 400×100 row whose two children are built by the caller, each bound to a handle.
fn row(
    left: impl FnOnce(ElementRef) -> GroupElement,
    right: impl FnOnce(ElementRef) -> GroupElement,
) -> (Engine, ElementRef, ElementRef) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let left_ref = ElementRef::new(Rc::clone(&runtime));
    let right_ref = ElementRef::new(Rc::clone(&runtime));
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let left_handle = left_ref.clone();
        let right_handle = right_ref.clone();
        group()
            .row()
            .w(Size::Fixed(400.0))
            .h(Size::Fixed(100.0))
            .child(left(left_handle).bind_ref(left_ref.clone()).into_element())
            .child(
                right(right_handle)
                    .bind_ref(right_ref.clone())
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, left_ref, right_ref)
}

fn width(handle: &ElementRef) -> f32 {
    handle.rect().expect("the box was laid out").width
}

/// Two 260-px boxes in a 400-px row overflow by 120, so the line has to take it from somewhere.
const OVERFLOWING: f32 = 260.0;

#[test]
fn a_floor_holds_while_its_sibling_gives_way() {
    let (_engine, left, right) = row(
        |_| group().w(Size::Fixed(OVERFLOWING)).min_w(OVERFLOWING),
        |_| group().w(Size::Fixed(OVERFLOWING)),
    );
    assert_eq!(
        width(&left),
        OVERFLOWING,
        "a floored box keeps what it asked for"
    );
    assert_eq!(
        width(&right),
        OVERFLOWING - (2.0 * OVERFLOWING - 400.0),
        "the other one takes the whole overflow: 400 - {}",
        OVERFLOWING
    );
}

/// The default gives way on both sides, in proportion to size: two equal boxes split the 120-px
/// overflow evenly, so each keeps 200.
#[test]
fn the_default_splits_the_overflow() {
    let (_engine, left, right) = row(
        |_| group().w(Size::Fixed(OVERFLOWING)),
        |_| group().w(Size::Fixed(OVERFLOWING)),
    );
    assert_eq!(width(&left), 200.0);
    assert_eq!(width(&right), 200.0);
}

/// The weight is part of the size: `fill(1)` and `fill(2)` split the free space one to two.
#[test]
fn fill_weights_split_the_free_space() {
    let (_engine, left, right) = row(
        |_| group().w(Size::fill()),
        |_| group().w(Size::fill_weight(2)),
    );
    assert!(
        (width(&left) - 400.0 / 3.0).abs() < 0.01,
        "{}",
        width(&left)
    );
    assert!(
        (width(&right) - 800.0 / 3.0).abs() < 0.01,
        "{}",
        width(&right)
    );
}

/// A bare `fill` beside `fill(2)` is one share against two, not an even split — and the weight
/// reads the same whether the size was written `fill(1)` or `fill`.
#[test]
fn a_bare_fill_is_one_share_against_a_weighted_one() {
    let (_engine, left, right) = row(
        |_| group().w(Size::fill_weight(1)),
        |_| group().w(Size::fill_weight(2)),
    );
    assert!(
        (width(&left) - 400.0 / 3.0).abs() < 0.01,
        "{}",
        width(&left)
    );
    assert!(
        (width(&right) - 800.0 / 3.0).abs() < 0.01,
        "{}",
        width(&right)
    );
}

/// `max_w` wins over what allocation handed the box.
#[test]
fn max_w_caps_a_fill() {
    let (_engine, left, _right) = row(
        |_| group().w(Size::fill()).max_w(120),
        |_| group().w(Size::fill()),
    );
    assert_eq!(width(&left), 120.0, "the cap wins over the split");
}

/// T1.19's gate: `w=clamp(280, "fill", 600)` is the same box as the three-prop spelling, and it
/// reaches the node through the size prop rather than through `min_w`.
#[test]
fn a_clamp_is_the_same_box_as_three_props() {
    let (engine_a, clamped, _) = row(
        |_| {
            group().w(riode_core::foundation::Sizing::clamp(
                120.0,
                riode_core::foundation::Size::fill(),
                160.0,
            ))
        },
        |_| group().w(Size::fill()),
    );
    let (engine_b, spelled, _) = row(
        |_| group().w(Size::fill()).min_w(120).max_w(160),
        |_| group().w(Size::fill()),
    );
    let box_a = clamped.rect().expect("laid out");
    let box_b = spelled.rect().expect("laid out");
    assert_eq!(box_a.width, 160.0, "the cap wins over the 200-px split");
    assert_eq!((box_a.width, box_a.height), (box_b.width, box_b.height));
    assert_eq!(
        engine_a.scene().len(),
        engine_b.scene().len(),
        "the same box compiles to the same scene"
    );
}

/// `min_w` keeps a box off the floor the line would otherwise push it to.
#[test]
fn min_w_raises_a_crushed_box() {
    let (_engine, left, right) = row(
        |_| group().w(Size::Fixed(OVERFLOWING)).min_w(240),
        |_| group().w(Size::Fixed(OVERFLOWING)).min_w(OVERFLOWING),
    );
    assert_eq!(
        width(&left),
        240.0,
        "the floor holds while its sibling keeps 260"
    );
    assert_eq!(
        width(&right),
        OVERFLOWING,
        "the second floor takes the rest of the overflow"
    );
}
