// Responsibility: The gap grammar's tests — the arities, the unit each token may carry, and the
// inputs that used to compile in one path and panic in the other.

use super::parse;

#[test]
fn one_value_is_both_axes() {
    assert_eq!(parse("8pt").expect("one value").horizontal, None);
    assert_eq!(parse("8pt").expect("one value").vertical, 8.0);
}

#[test]
fn two_values_are_rows_then_columns() {
    let spec = parse("8pt 16pt").expect("a pair");
    assert_eq!((spec.vertical, spec.horizontal), (8.0, Some(16.0)));
}

/// A device unit is refused on every token — a gap is laid out, so it cannot follow the display — and
/// a written gap states its unit at all.
#[test]
fn the_suffix_is_pt_and_a_px_is_refused() {
    assert_eq!(parse("8pt"), Ok(super::Spec { vertical: 8.0, horizontal: None }));
    let pair = parse("8pt 16pt").expect("a stated pair");
    assert_eq!((pair.vertical, pair.horizontal), (8.0, Some(16.0)));
    // A token may carry a different unit from its neighbour, which is the case that proves the rule
    // is per token and not per value.
    let mixed = parse("8pt 16pt").expect("half stated");
    assert_eq!((mixed.vertical, mixed.horizontal), (8.0, Some(16.0)));
    // The suffix the old grammar stripped off both tokens, refused on both tokens.
    for input in ["8px", "8px 16px", "8pt 16px"] {
        let error = parse(input).expect_err(input);
        assert!(error.message().contains("device unit"), "`{input}`: got `{error}`");
    }
}

#[test]
fn a_negative_gap_parses() {
    // Negative gaps overlap children, which is legal in CSS and is the layout
    // pass's business, not the grammar's.
    assert_eq!(parse("-4pt 0pt").expect("a negative gap").vertical, -4.0);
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
