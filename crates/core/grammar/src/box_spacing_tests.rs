// Responsibility: Tests for the box-spacing grammar — the four CSS arities, the unit each token may
// carry, and the arity each one reports.

use super::*;

fn all(value: f32) -> Spec {
    let side = Some(value);
    Spec {
        top: side,
        right: side,
        bottom: side,
        left: side,
        arity: Arity::All,
    }
}

/// Four sides as written, `None` where the form said `_`.
fn sides(top: Option<f32>, right: Option<f32>, bottom: Option<f32>, left: Option<f32>) -> Spec {
    Spec {
        top,
        right,
        bottom,
        left,
        arity: Arity::Sides,
    }
}

#[test]
fn one_value_is_every_side() {
    assert_eq!(parse("12pt"), Ok(all(12.0)));
}

/// A written length states its unit, and a refusal says which one to add — the box spacing is the
/// first place an author meets the rule, so it is the place the sentence is pinned.
#[test]
fn a_token_without_a_unit_names_the_one_to_write() {
    for input in ["12", "10 20", "4 8pt"] {
        let error = parse(input).expect_err(input);
        assert!(error.message().contains("states no unit"), "`{input}`: got `{error}`");
    }
}

#[test]
fn two_values_are_vertical_then_horizontal() {
    assert_eq!(
        parse("10pt 20pt"),
        Ok(Spec {
            top: Some(10.0),
            right: Some(20.0),
            bottom: Some(10.0),
            left: Some(20.0),
            arity: Arity::Axis,
        })
    );
}

#[test]
fn three_values_name_the_bottom_and_share_the_horizontal() {
    assert_eq!(
        parse("10pt 20pt 30pt"),
        Ok(sides(Some(10.0), Some(20.0), Some(30.0), Some(20.0)))
    );
}

#[test]
fn four_values_run_clockwise_from_the_top() {
    assert_eq!(
        parse("4pt 8pt 4pt 8pt"),
        Ok(sides(Some(4.0), Some(8.0), Some(4.0), Some(8.0)))
    );
}

/// A padding and a margin are laid out, so the only suffix is `pt` and a `px` is refused rather than
/// converted.
#[test]
fn the_suffix_is_pt_and_a_px_is_refused() {
    let mixed = parse("4pt 8pt").expect("parses");
    assert_eq!(mixed.sides(), [Some(4.0), Some(8.0), Some(4.0), Some(8.0)]);
    for input in ["4px", "4px 8pt", "4pt 8pt 4pt 8px"] {
        let error = parse(input).expect_err(input);
        assert!(error.message().contains("device unit"), "`{input}`: got `{error}`");
    }
}

#[test]
fn the_arity_is_the_precedence_rank_the_declaration_carries() {
    assert_eq!(parse("12pt").unwrap().arity, Arity::All);
    assert_eq!(parse("12pt 16pt").unwrap().arity, Arity::Axis);
    assert_eq!(parse("12pt 16pt 12pt").unwrap().arity, Arity::Sides);
    assert_eq!(parse("12pt 16pt 12pt 16pt").unwrap().arity, Arity::Sides);
}

#[test]
fn nothing_is_an_error_rather_than_zero() {
    let error = parse("   ").unwrap_err();
    assert!(error.message().contains("one to four"), "{error}");
}

#[test]
fn a_fifth_value_is_one_too_many() {
    let error = parse("1pt 2pt 3pt 4pt 5pt").unwrap_err();
    assert!(error.message().contains("at most four"), "{error}");
}

#[test]
fn a_word_is_not_a_length() {
    let error = parse("10pt wide").unwrap_err();
    assert!(error.message().contains("not a padding"), "{error}");
    assert_eq!(error.at(), 5);
}
