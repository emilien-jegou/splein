// Responsibility: Unit tests for the gradient literal parsers (linear and radial).


use super::*;
use syn::{LitStr, Path};

fn linear_ctor() -> Path {
    syn::parse_quote!(::riode_primitives::primitives::fill::Gradient::linear)
}

fn parse_linear_ok(body: &str) -> String {
    let prop = LitStr::new("fill", proc_macro2::Span::call_site());
    parse_linear(&prop, &linear_ctor(), body)
        .unwrap()
        .to_string()
}

fn parse_radial_ok(body: &str) -> String {
    let prop = LitStr::new("fill", proc_macro2::Span::call_site());
    let ctor = radial_ctor(&linear_ctor());
    parse_radial(&prop, &ctor, body).unwrap().to_string()
}

fn radial_error_text(body: &str) -> String {
    let prop = LitStr::new("fill", proc_macro2::Span::call_site());
    let ctor = radial_ctor(&linear_ctor());
    parse_radial(&prop, &ctor, body).unwrap_err().to_string()
}

#[test]
fn linear_lowers_to_the_linear_constructor() {
    let out = parse_linear_ok("90deg, #101014, #1C1C22");
    assert!(out.contains("Gradient :: linear"), "got: {out}");
    assert!(out.contains("0f32") && out.contains("1f32"), "bare stops spread: {out}");
}

#[test]
fn radial_lowers_to_the_radial_constructor_with_center_and_radius() {
    let out = parse_radial_ok("circle 64 at 0.5 0.25, #101014, #1C1C22");
    assert!(out.contains("Gradient :: radial"), "got: {out}");
    assert!(out.contains("64f32"), "the radius is emitted in pixels: {out}");
    assert!(out.contains("0.5f32") && out.contains("0.25f32"), "the center is emitted: {out}");
}

#[test]
fn the_circle_keyword_is_optional_and_percent_centers_work() {
    let out = parse_radial_ok("32px at 50% 50%, #101014, #1C1C22");
    assert!(out.contains("radial") && out.contains("32f32"), "got: {out}");
}

#[test]
fn positioned_stops_keep_their_positions_in_a_radial() {
    let out = parse_radial_ok("circle 64 at 0.5 0.5, 0.2 #101014, 80% #1C1C22");
    assert!(out.contains("0.2f32") && out.contains("0.8f32"), "got: {out}");
}

#[test]
fn a_malformed_header_is_refused_by_name() {
    for body in [
        "at 0.5 0.5, red",
        "circle -4 at 0.5 0.5, red",
        "64 0.5, red",
        "circle 64 farthest-corner, red",
        "circle 64",
    ] {
        let error = radial_error_text(body);
        assert!(error.contains("radial-gradient"), "`{body}`: {error}");
    }
}

#[test]
fn an_ellipse_sizing_is_refused_by_name_until_the_stage_grows_it() {
    let error = radial_error_text("ellipse, red, blue");
    assert!(error.contains("radial-gradient") && error.contains("not supported"), "{error}");
}
