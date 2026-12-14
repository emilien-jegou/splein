// Responsibility: The gap grammar's tests — the arities, the unit each token may carry, and the
// inputs that used to compile in one path and panic in the other.

use super::parse;
use crate::length::Measure;

/// The points a token stated, as a number a reader can compare — `None` for a device unit, which is
/// not a number of points until a surface resolves it.
fn points(measure: Measure) -> Option<f32> {
    match measure {
        Measure::Points(points) => Some(points.get()),
        Measure::Pixels(_) => None,
    }
}

#[test]
fn one_value_is_both_axes() {
    assert_eq!(parse("8pt").expect("one value").horizontal, None);
    assert_eq!(points(parse("8pt").expect("one value").vertical), Some(8.0));
}

#[test]
fn two_values_are_rows_then_columns() {
    let spec = parse("8pt 16pt").expect("a pair");
    assert_eq!(points(spec.vertical), Some(8.0));
    assert_eq!(spec.horizontal.map(points), Some(Some(16.0)));
}

/// A gap takes both units — `pt` is a layout distance and `px` is a device one — and keeps which it
/// was, so the resolution happens once, where the surface is known. A written gap still states a unit.
#[test]
fn the_two_units_survive_the_parse() {
    assert_eq!(
        parse("8pt"),
        Ok(super::Spec {
            vertical: Measure::Points(crate::Finite::new(8.0).unwrap()),
            horizontal: None
        })
    );
    // The device unit reaches layout still a pixel: it is not converted here.
    assert_eq!(points(parse("8px").expect("a device gap").vertical), None);
    // A token may carry a different unit from its neighbour, which is the case that proves the rule
    // is per token and not per value.
    let mixed = parse("8px 16pt").expect("mixed units");
    assert_eq!(points(mixed.vertical), None);
    assert_eq!(mixed.horizontal.map(points), Some(Some(16.0)));
}

/// A share is refused by name: the only box a gap could be a share of is the container's own, and
/// that is a decision nobody has made — so the sentence says so instead of "not a length".
#[test]
fn a_share_is_refused_and_says_why() {
    for input in ["5%", "5% 8pt", "8pt 5%"] {
        let error = parse(input).expect_err(input);
        assert!(error.message().contains("not a share"), "`{input}`: got `{error}`");
    }
}

#[test]
fn a_negative_gap_parses() {
    // Negative gaps overlap children, which is legal in CSS and is the layout
    // pass's business, not the grammar's.
    assert_eq!(points(parse("-4pt 0pt").expect("a negative gap").vertical), Some(-4.0));
}

#[test]
fn a_wrong_value_names_the_grammar() {
    for (input, expected) in [
        ("", "needs a value"),
        ("wide", "is not a gap"),
        ("8pt wide", "is not a gap"),
        ("8pt 16pt 24pt", "one value or two"),
    ] {
        let error = parse(input).expect_err(input);
        assert!(
            error.message().contains(expected),
            "`{input}`: got `{error}`"
        );
    }
}

#[test]
fn a_non_finite_value_is_refused() {
    assert!(parse("inf").is_err(), "`inf` is not a gap");
}
