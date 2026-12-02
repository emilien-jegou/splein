// Responsibility: Proof that the paint literal grammars — `fill=gradient`,
// `shadow=`, `outline=` — lower to constructors at macro expansion, and that
// each lands in its own paint slot.

//! These are the build-time grammars of T5.1/T5.2: the `view!` macro parses
//! the literal and emits the constructor call, so a designer-pasted string
//! never reaches the runtime. Each grammar lands in its own paint slot
//! (`fill` in surface, `shadow` in underlay, `outline` after children).

use riode_elements_macros::view;
use riode_primitives::props::{fill, outline, shadow};

#[test]
fn fill_takes_a_linear_gradient_literal() {
    let built = view! {
        <g fill="linear-gradient(90deg, #101014, #1C1C22)" />
    };
    let def = built.into_def();
    let paint = &def.paint;
    let surface = paint.surface.as_ref().expect("the gradient landed in surface");
    assert_eq!(surface.passes.len(), 1, "one gradient stage");
}

#[test]
fn shadow_takes_the_box_shadow_offsets() {
    let built = view! {
        <g shadow="0 8 32 0 #00000060" />
    };
    let def = built.into_def();
    assert!(def.paint.underlay.is_some(), "the shadow landed in underlay");
}

#[test]
fn outline_takes_width_color_and_gap() {
    let built = view! {
        <g outline="2 #6366F1 2" />
    };
    let def = built.into_def();
    assert!(
        def.paint.after_children.is_some(),
        "the outline landed after children"
    );
}

#[test]
fn a_literal_keeps_the_constructor_form_for_live_values() {
    // A non-literal value keeps the constructor form — the static/live split:
    let paint = riode_primitives::primitives::fill::Gradient::linear(
        90.0,
        [(0.0, 0x101014), (1.0, 0x1C1C22)],
    );
    let built = view! { <g fill={paint} /> };
    let def = built.into_def();
    let surface = def.paint.surface.as_ref().expect("the gradient landed");
    assert_eq!(surface.passes.len(), 1, "one gradient stage");
}

#[test]
fn fill_takes_a_radial_gradient_literal() {
    let built = view! {
        <g fill="radial-gradient(circle 64 at 0.5 0.5, #101014, #1C1C22)" />
    };
    let def = built.into_def();
    let surface = def.paint.surface.as_ref().expect("the radial gradient landed");
    assert_eq!(surface.passes.len(), 1, "one radial gradient stage");
}
