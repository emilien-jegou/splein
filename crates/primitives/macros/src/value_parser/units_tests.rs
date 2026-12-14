// Responsibility: Proves the unit model at the attribute — `px` refused on what is laid out, kept on
// what is painted — through the same two doors the `view!` macro expands, not through the grammar.

//! `riode_grammar::length`'s tests prove the rule; they cannot prove it is the rule the macro applies.
//! The macro has two doors, and they disagree by design:
//!
//! - [`parse_size`] renders `w=`/`h=` — laid out, so `8px` is refused and the sentence names the
//!   property and the fix.
//! - [`parse_length`] renders the scalar lengths — `p=`, `m=`, `fs=`, `min-w=` — laid out too, same
//!   refusal; what a number with *no* unit means there is the property's own answer, asked of the
//!   vocabulary, so an allocation takes `min-w="120"` and a distance refuses `x="12"`.
//! - [`parse_outline`] renders `outline=` — painted, so `1px` is accepted and keeps its unit.
//!
//! A regression here is not a wrong number: it is `w="8px"` compiling into a box whose size follows
//! the display, which is the bug the two units exist to prevent.

use super::layout::parse_size;
use super::model::SizeSyntax;
use super::paint::parse_outline;
use super::scalar::parse_length;
use proc_macro2::Span;
use syn::LitStr;

fn literal(value: &str) -> LitStr {
    LitStr::new(value, Span::call_site())
}

fn size(prop: &str, value: &str) -> Result<String, String> {
    let syntax = SizeSyntax {
        prop: literal(prop),
        // Any type path: `parse_size` renders whatever it is handed, and the shape of the tokens is
        // what these probes read.
        ty: syn::parse_quote! { ::riode::foundation::Size },
    };
    parse_size(syntax, &literal(value))
        .map(|tokens| tokens.to_string())
        .map_err(|error| error.to_string())
}

fn length(prop: &str, value: &str) -> Result<String, String> {
    parse_length(&literal(prop), &literal(value))
        .map(|tokens| tokens.to_string())
        .map_err(|error| error.to_string())
}

fn outline(value: &str) -> Result<String, String> {
    parse_outline(&literal("outline"), &literal(value))
        // Token streams are rendered with a space per token, so the assertions below read them as
        // one string rather than guessing where the spaces fall.
        .map(|tokens| tokens.to_string().replace(' ', ""))
        .map_err(|error| error.to_string())
}

/// `w="8px"` does not compile, and the error names the property, the value and the reason.
///
/// The message is the product here: a refusal that only said "invalid value" would leave the author
/// to guess whether the unit is wrong or the number is.
#[test]
fn a_device_unit_is_refused_where_a_size_is_laid_out() {
    let error = size("w", "8px").expect_err("a pixel width is not a width");

    assert!(error.contains("`w`"), "the property is named: {error}");
    assert!(error.contains("8px"), "the value is quoted: {error}");
    assert!(error.contains("device unit"), "the reason is given: {error}");
    assert!(
        error.contains("pt"),
        "the error says what to write instead: {error}"
    );
}

/// A bare number and a stated point are the same size — `8` is `8pt`, which is the convention a
/// `pt`-default unit model owes its readers.
#[test]
fn a_bare_number_and_a_stated_point_render_one_size() {
    let bare = size("w", "8").expect("a bare number is points");
    let stated = size("w", "8pt").expect("a stated point is points");

    assert_eq!(bare, stated, "{bare} vs {stated}");
    assert!(bare.contains("Fixed"), "{bare}");
    assert!(bare.contains('8'), "{bare}");
}

/// The ratio units still render after the length module took over the number: `%` and the four
/// viewport ratios are not lengths and must not be read as one.
#[test]
fn a_ratio_is_not_a_length() {
    let percent = size("w", "50%").expect("a percentage");

    assert!(percent.contains("Percent"), "{percent}");
    assert!(percent.contains("0.5"), "the division happens once: {percent}");
}

/// A scalar length is laid out, so it refuses a device unit exactly as a size does — one rule, two
/// doors, one sentence.
#[test]
fn a_scalar_length_refuses_a_device_unit() {
    let error = length("p", "12px").expect_err("a pixel padding is not a padding");

    assert!(error.contains("`p`"), "the property is named: {error}");
    assert!(error.contains("device unit"), "the reason is given: {error}");
    let points = length("p", "12pt").expect("a stated point is a padding");
    assert!(points.contains("12"), "{points}");
}

/// What a written length does *not* state is the property's answer, not the grammar's: a bound is
/// allocation, so `min-w="120"` is 120 points, and a distance is not, so `x="12"` still refuses.
///
/// This is the one thing the two doors disagree about after the unit rule, and asking the vocabulary
/// is what keeps `min-w="120"` and `w="240"` one rule rather than two that happen to agree.
#[test]
fn a_bare_number_in_a_string_belongs_to_the_property() {
    let bare = length("min-w", "120").expect("a bound is allocation: the number needs no unit");
    let stated = length("min-w", "120pt").expect("a stated point is a bound");
    assert_eq!(bare, stated, "{bare} vs {stated}");

    let error = length("x", "12").expect_err("a distance states its unit");
    assert!(
        error.contains("states no unit"),
        "the sentence is the length's own: {error}"
    );
}

/// `outline="1px"` compiles, and it compiles to a `Measure::Pixels` — the unit reaches the pass
/// instead of being resolved at expansion, because the surface does not exist yet.
///
/// This is the other half of the rule, and it is deliberately not symmetric with a size: a painted
/// length's bare number is a **pixel**, so `outline="1"` and `outline="1px"` are one hairline and
/// `outline="1pt"` is the one that grows with the display. A tree that refused `px` everywhere would
/// be as wrong as one that accepted it everywhere: a focus ring that doubles is a blurry ring.
#[test]
fn a_painted_length_keeps_its_device_unit() {
    let pixel = "Measure::Pixels(::riode::foundation::Finite::constant(1.0))";
    let point = "Measure::Points(::riode::foundation::Finite::constant(1.0))";

    let stated = outline("1px #FFFFFF").expect("a one pixel ring");
    assert!(stated.contains(pixel), "the width keeps its pixel: {stated}");

    let bare = outline("1 #FFFFFF").expect("a bare number on a painted length");
    assert!(
        bare.contains(pixel),
        "a painted length reads a bare number as a pixel: {bare}"
    );

    let points = outline("1pt #FFFFFF").expect("a stated point");
    assert!(points.contains(point), "a stated point is kept: {points}");
}
