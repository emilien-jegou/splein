// Responsibility: The grid-columns grammar's tests — the count, both repeat modes, and the two
// refusals the two old implementations disagreed about.

use super::{parse, Spec};

#[test]
fn a_count_is_a_fixed_column_count() {
    assert_eq!(parse("3").expect("a count"), Spec::Count(3));
    assert_eq!(parse("  12  ").expect("trimmed"), Spec::Count(12));
}

#[test]
fn both_repeat_modes_carry_their_minimum() {
    assert_eq!(
        parse("repeat(auto-fit, 180)").expect("auto-fit"),
        Spec::Fit { min: 180.0 }
    );
    assert_eq!(
        parse("repeat(auto-fill, 120)").expect("auto-fill"),
        Spec::Fill { min: 120.0 }
    );
    // Whitespace inside the parentheses is the author's business.
    assert_eq!(
        parse(" repeat( auto-fit , 180 ) ").expect("spaced"),
        Spec::Fit { min: 180.0 }
    );
}

/// The two refusals the attribute made and the run-time reader did not: a zero count resolved to no
/// columns, and a non-finite minimum made a fit undividable. Both are one answer now.
#[test]
fn zero_columns_and_a_non_finite_minimum_are_refused() {
    let error = parse("0").expect_err("a count starts at 1");
    assert!(error.message().contains("starts at 1"), "{error}");
    assert!(parse("repeat(auto-fit, inf)").is_err(), "inf is not a width");
    assert!(parse("repeat(auto-fill, NaN)").is_err(), "NaN is not a width");
}

#[test]
fn a_refusal_names_the_word_to_write() {
    let error = parse("three").expect_err("not a count");
    assert!(error.message().contains("not a column count"), "{error}");
    let error = parse("repeat(auto, 180)").expect_err("not a mode");
    assert!(error.message().contains("`auto-fit`"), "{error}");
    let error = parse("repeat(auto-fit)").expect_err("no minimum");
    assert!(error.message().contains("auto-fit"), "{error}");
    let error = parse("").expect_err("nothing");
    assert!(error.message().contains("column count"), "{error}");
}
