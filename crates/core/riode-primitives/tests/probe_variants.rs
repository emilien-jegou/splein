// Responsibility: Probe that shape-variant props parse and bind through the facade.
use riode_elements_macros::view;
// Marker types the lowered generics name: `prop::<fill>` needs `fill` in
// scope, and the shadow grammar's ctor references the `shadow` marker.
use riode_primitives::fill::fill;
use riode_primitives::props::outline;
use riode_primitives::props::shadow;

#[test]
fn bare_hex_lowers_to_the_colour_ctor() {
    let _ = view! { <g fill="#101014" /> };
}

#[test]
fn box_shadow_lower_to_the_shadow_tuple() {
    let _ = view! { <g shadow="0 8 32 0 #00000060" /> };
}

#[test]
fn outline_lower_to_the_outline_tuple() {
    let _ = view! { <g outline="2 #6366F1 2" /> };
}

#[test]
fn linear_gradient_lowers_to_the_gradient_ctor() {
    let _ = view! { <g fill="linear-gradient(90deg, #101014, #1C1C22)" /> };
}
