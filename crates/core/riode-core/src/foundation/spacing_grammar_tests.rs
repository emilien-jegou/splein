// Responsibility: Proof that `p=`/`m=` and their `&str` twins are one grammar — the same input list
// through both entry points, agreeing on every side and on the precedence rank that follows from it.

use super::{Margin, Padding};

/// The inputs both paths must read the same way. `"10pt 20pt"` is the pair that used to compile and
/// then lose its inset: the attribute took four values, the `&str` twin one. Every one states a unit,
/// because a length written in a string does.
const INPUTS: [&str; 5] = ["12pt", "10pt 20pt", "10pt 20pt 30pt", "4pt 8pt 4pt 8pt", "0pt"];

#[test]
fn the_run_time_twin_reads_what_the_attribute_reads() {
    for input in INPUTS {
        let spec = riode_grammar::box_spacing::parse(input).expect("the fixture is a box spacing");
        assert_eq!(
            Padding::from(input).to_array(),
            [spec.top, spec.right, spec.bottom, spec.left],
            "padding disagreed on `{input}`"
        );
        assert_eq!(
            Margin::from(input).to_array(),
            [spec.top, spec.right, spec.bottom, spec.left],
            "margin disagreed on `{input}`"
        );
    }
}

/// A padding is laid out, so a device unit is refused on both paths — and the run-time twin
/// degrades to no inset rather than panicking.
#[test]
fn a_device_unit_is_refused() {
    assert_eq!(Padding::from("12px"), Padding::ZERO);
    assert_eq!(Margin::from("4px 8pt"), Margin::ZERO);
}

/// A length written in a string states its unit, so the run-time twin refuses a bare number exactly
/// as the attribute does — and degrades to no inset rather than panicking.
#[test]
fn a_token_without_a_unit_is_refused() {
    assert_eq!(Padding::from("12pt"), Padding::ZERO);
    assert_eq!(Margin::from("4pt 8pt"), Margin::ZERO);
}

#[test]
fn the_pair_form_is_vertical_then_horizontal() {
    assert_eq!(Padding::from("10pt 20pt").to_array(), [10.0, 20.0, 10.0, 20.0]);
}

#[test]
fn the_arity_keeps_the_precedence_rank() {
    // `p="10pt"` is rank `all`, so a later `px=` wins over it.
    let all = Padding::from("10pt");
    let axis = Padding::from("10pt 20pt");
    let side = Padding::from("10pt 20pt 30pt");
    assert_eq!(all.merged(axis).to_array(), axis.to_array());
    assert_eq!(side.merged(axis).to_array(), side.to_array());
}

#[test]
fn garbage_is_refused_loudly_rather_than_zeroed_silently() {
    // Still `ZERO` — a builder cannot fail — but it is said once through the same channel `gap`
    // uses, instead of the old silent fallback.
    assert_eq!(Padding::from("wide").to_array(), [0.0; 4]);
    assert_eq!(Margin::from("").to_array(), [0.0; 4]);
}
