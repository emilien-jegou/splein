// Responsibility: The gap grammar's tests — the arities, the per-token `px` suffix, and the
// inputs that used to compile in one path and panic in the other.

use super::parse;

#[test]
fn one_value_is_both_axes() {
    assert_eq!(parse("8").expect("one value").horizontal, None);
    assert_eq!(parse("8").expect("one value").vertical, 8.0);
}

#[test]
fn two_values_are_rows_then_columns() {
    let spec = parse("8 16").expect("a pair");
    assert_eq!((spec.vertical, spec.horizontal), (8.0, Some(16.0)));
}

/// `8px 16px` is the input that used to compile and then panic: the compiler
/// path stripped the suffix off both tokens, the run-time one only off the
/// single-value form.
#[test]
fn a_px_suffix_is_accepted_on_each_value() {
    let single = parse("8px").expect("one suffixed value");
    assert_eq!((single.vertical, single.horizontal), (8.0, None));
    let pair = parse("8px 16px").expect("a suffixed pair");
    assert_eq!((pair.vertical, pair.horizontal), (8.0, Some(16.0)));
    // Mixed is the same grammar, not a third case.
    let mixed = parse("8 16px").expect("half suffixed");
    assert_eq!((mixed.vertical, mixed.horizontal), (8.0, Some(16.0)));
}

#[test]
fn a_negative_gap_parses() {
    // Negative gaps overlap children, which is legal in CSS and is the layout
    // pass's business, not the grammar's.
    assert_eq!(parse("-4 0").expect("a negative gap").vertical, -4.0);
}

#[test]
fn a_wrong_value_names_the_grammar() {
    for (input, expected) in [
        ("", "needs a value"),
        ("wide", "is not a number"),
        ("8 wide", "is not a number"),
        ("8 16 24", "one value or two"),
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
