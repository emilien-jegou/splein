// Responsibility: Tests for the box-spacing grammar — the four CSS arities, the `px` suffix, and
// the arity each one reports.

use super::*;

fn all(value: f32) -> Spec {
    Spec {
        top: value,
        right: value,
        bottom: value,
        left: value,
        arity: Arity::All,
    }
}

#[test]
fn one_value_is_every_side() {
    assert_eq!(parse("12"), Ok(all(12.0)));
    assert_eq!(parse("12px"), Ok(all(12.0)));
}

#[test]
fn two_values_are_vertical_then_horizontal() {
    assert_eq!(
        parse("10 20"),
        Ok(Spec {
            top: 10.0,
            right: 20.0,
            bottom: 10.0,
            left: 20.0,
            arity: Arity::Axis,
        })
    );
}

#[test]
fn three_values_name_the_bottom_and_share_the_horizontal() {
    assert_eq!(
        parse("10 20 30"),
        Ok(Spec {
            top: 10.0,
            right: 20.0,
            bottom: 30.0,
            left: 20.0,
            arity: Arity::Sides,
        })
    );
}

#[test]
fn four_values_run_clockwise_from_the_top() {
    assert_eq!(
        parse("4px 8px 4px 8px"),
        Ok(Spec {
            top: 4.0,
            right: 8.0,
            bottom: 4.0,
            left: 8.0,
            arity: Arity::Sides,
        })
    );
}

#[test]
fn the_suffix_is_optional_per_token() {
    let mixed = parse("4px 8").expect("parses");
    assert_eq!((mixed.top, mixed.right, mixed.bottom, mixed.left), (4.0, 8.0, 4.0, 8.0));
}

#[test]
fn the_arity_is_the_precedence_rank_the_declaration_carries() {
    assert_eq!(parse("12").unwrap().arity, Arity::All);
    assert_eq!(parse("12 16").unwrap().arity, Arity::Axis);
    assert_eq!(parse("12 16 12").unwrap().arity, Arity::Sides);
    assert_eq!(parse("12 16 12 16").unwrap().arity, Arity::Sides);
}

#[test]
fn nothing_is_an_error_rather_than_zero() {
    let error = parse("   ").unwrap_err();
    assert!(error.message().contains("one to four"), "{error}");
}

#[test]
fn a_fifth_value_is_one_too_many() {
    let error = parse("1 2 3 4 5").unwrap_err();
    assert!(error.message().contains("at most four"), "{error}");
}

#[test]
fn a_word_is_not_a_number_of_pixels() {
    let error = parse("10 wide").unwrap_err();
    assert!(error.message().contains("not a number of pixels"), "{error}");
    assert_eq!(error.at(), 3);
}
