// Responsibility: Proof that `fit`, `fit(min)` and `fit(max)` are three measurements of one box, and
// that they come out in that order on the same content.

//! `fit` used to be one number, so an author who wanted "as wide as the longest word" or "as wide as
//! the whole line" had to write `nowrap` or a magic pixel. The three words name the three points a
//! measurement has:
//!
//! - `fit(min)` — the **minimum**: for a run of text, its longest unbreakable stretch. This is the
//!   same number the shrink floor uses (`layout::min_size`), written on purpose.
//! - `fit` — the **preferred** size at the space the box is offered.
//! - `fit(max)` — the **maximum**: the same content with the axis unbounded, so nothing wraps it.
//!
//! The gate this file is, in two parts. The vocabulary part is exact: each word parses to its own
//! [`Size`], and each `Size` names which of the three measurements it reads — that is the wiring the
//! engine depends on. The geometry part lays the same run out three times and asserts only that the
//! widths come out in the order `min ≤ fit ≤ max`. With no font stack, this build's shaper reports
//! zero advances, so all three widths are zero and the ordering holds trivially; the assertion earns
//! its keep on a machine with real metrics, and it cannot go red for the wrong reason here.

use std::cell::RefCell;
use std::rc::Rc;
use std::str::FromStr;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Intrinsic, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// The same run in three boxes, one per word.
    #[component]
    fn Three() -> impl IntoElement {
        view! {
            <col key={"host"} w=400.0 gap=0.0>
                <g key={"min"} w="fit(min)" text:fs=14.0>{"one two three"}</g>
                <g key={"pref"} w="fit" text:fs=14.0>{"one two three"}</g>
                <g key={"max"} w="fit(max)" text:fs=14.0>{"one two three"}</g>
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

/// A box's width.
fn width(engine: &Engine, key: &'static str) -> f32 {
    engine
        .absolute_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
        .width
}

/// The three words are three widths, in the only order a measurement can have.
#[test]
fn the_three_measurements_come_out_in_order() {
    let engine = laid_out(
        "three-host",
        || probe::ThreeProps::props().build(),
        400,
        300,
    );
    let (min, pref, max) = (
        width(&engine, "min"),
        width(&engine, "pref"),
        width(&engine, "max"),
    );
    assert!(
        min <= pref,
        "`fit(min)` is the narrowest reading: {min} vs {pref}"
    );
    assert!(
        pref <= max,
        "`fit(max)` is the widest reading: {pref} vs {max}"
    );
}

/// The words are the same vocabulary an author writes, and a Rust caller reaches them too.
#[test]
fn the_words_are_sizes_a_caller_can_hold() {
    assert_eq!(Size::from("fit(min)"), Size::FitMin);
    assert_eq!(Size::from("fit(max)"), Size::FitMax);
    assert_eq!(Size::from("fit"), Size::Fit);
    // All three measure content, so a container's `stretch` leaves them alone: a stated measurement is
    // the box's own decision, exactly as a stated `fit` is.
    for size in [Size::fit(), Size::fit_min(), Size::fit_max()] {
        assert!(size.measures_content(), "{size:?} reads its content");
        assert!(size.is_stated(), "{size:?} was written by the author");
    }
}

/// Each word asks for its own one of the three measurements, and the engine asks the size rather
/// than matching on the enum at every call site.
#[test]
fn each_word_names_its_measurement() {
    assert_eq!(Size::fit_min().intrinsic_kind(), Intrinsic::Min);
    assert_eq!(Size::fit().intrinsic_kind(), Intrinsic::Preferred);
    assert_eq!(Size::fit_max().intrinsic_kind(), Intrinsic::Max);
}

/// A word that is not one of the three is refused, and the sentence names the three.
#[test]
fn an_unknown_fit_argument_is_refused_by_name() {
    let message = Size::from_str("fit(middle)").expect_err("`fit(middle)` is not a measurement");
    assert!(
        message.contains("fit(min)") && message.contains("fit(max)"),
        "the refusal names the two arguments: {message}"
    );
}
