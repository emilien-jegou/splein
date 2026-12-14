// Responsibility: A paint attribute may be a live closure — the marker channel's dynamic leg, which
// the grammar-hole work depends on and which nothing pinned.

//! `fill={move || Paint::from(tint.get())}` reaches `PaintSlot::Args` through `IntoProp`,
//! which already carries an `Fn() -> T` impl. Two things are worth pinning. First, that the attribute
//! lowering accepts a closure at all — `view!` resolves the marker by name and the value has to
//! satisfy the prop's own bound, which is a compile-time claim. Second, that the entry it produces
//! paints through the same marker a literal does: a closure is a value producer, not a different
//! kind of prop.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::foundation::Color;
use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime, Signal};
use riode_primitives_macros::view;
use riode_primitives::fill::{fill, Paint};
use riode_primitives::props::{mask, outline, shape, stroke};

/// The DSL claim, as a function that has to compile: the attribute takes a producer, and the marker
/// is resolved by name from the same table a literal goes through.
#[allow(dead_code)]
fn live_fill(tint: Signal<Color>) -> impl IntoElement {
    view! { <g fill={move || Paint::from(tint.get())} /> }
}

/// And the same claim one level down: a *grammar* literal with a hole keeps the grammar's fixed text
/// at compile time and takes the live part at read time, which is the whole point of the holes work —
/// there is no expression form for "a shadow whose blur is live".
#[allow(dead_code)]
fn holed_shadow(blur: Signal<f32>) -> impl IntoElement {
    view! { <g shadow="0pt 8pt {blur.get()} 0pt #00000040" /> }
}

/// And the same for a paint: a gradient whose stop is live keeps the gradient's own grammar, which has
/// no expression form at all — `linear-gradient(...)` is a string, not a constructor the DSL spells.
#[allow(dead_code)]
fn holed_gradient(tint: Signal<Color>) -> impl IntoElement {
    view! { <g fill="linear-gradient(90deg, #101014, {tint.get()})" /> }
}

/// The geometry, mask and ring grammars take the same hole, each re-read through its own parser: one
/// row per grammar is the point — the macro knows none of these words.
#[allow(dead_code)]
fn holed_geometry(radius: Signal<f32>, x: Signal<f32>) -> impl IntoElement {
    view! {
        <g
            shape="rounded {radius.get()}"
            mask="box({radius.get()}) minus band(45, 40)"
            transform="translate {x.get()} 0pt"
            outline="{radius.get()} #6366F1 2"
            stroke="{radius.get()} #FFFFFF14" />
    }
}

/// The live spelling and the literal spelling reach the same slot: one evaluates a producer, the
/// other a value, and neither is a special case downstream.
#[test]
fn a_closure_fill_paints_like_a_literal() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::default()));
    let _ambient = ambient_guard(&runtime);
    let _cx = Cx::new(Rc::clone(&runtime));
    let tint = Signal::new(Rc::clone(&runtime), Color::hex(0x00FF00));

    let live = riode_primitives::group::build()
        .prop::<fill>(move || Paint::from(tint.get()))
        .into_def();
    let still = riode_primitives::group::build()
        .prop::<fill>(Paint::from(Color::hex(0xFF0000)))
        .into_def();

    assert!(
        live.bindings.paint.is_some(),
        "a producer rides the dynamic paint binding, which is re-evaluated under the subscriber"
    );
    assert!(
        still.paint.surface.is_some(),
        "a literal resolves now and stays in the static paint"
    );
    assert!(
        still.bindings.paint.is_none(),
        "and does not pay for a binding it does not need"
    );
}

/// A run's ink is the same lane as a container's paint: a grammar literal and a producer both satisfy
/// the one bound, because `color=` writes the deferred entry `text:color=` writes (2026-12-16). The
/// trap this closes is a plain `color={sig}` that looked live and was a still frame.
#[allow(dead_code)]
fn live_run_ink(tint: Signal<Color>) -> impl IntoElement {
    view! {
        <col>
            <text color="red">"literal"</text>
            <text color={move || tint.get()}>"producer"</text>
        </col>
    }
}
