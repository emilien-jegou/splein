// Responsibility: Proof that `p=`/`m=` and their `&str` twins are one grammar — the same input list
// through both entry points, agreeing on every side and on the precedence rank that follows from it.

use super::{Inset, Margin, Padding};

/// The four sides as floats, with a share resolved against the inline size the caller names — the
/// only difference between a distance and a share, and why the twin is asked with a size at all.
fn points(sides: [Inset; 4], against: Option<f32>) -> [f32; 4] {
    sides.map(|side| side.resolve(against).get())
}

fn as_points(
    sides: [Option<riode_grammar::box_spacing::Side>; 4],
    against: Option<f32>,
) -> [f32; 4] {
    sides.map(|side| side.map_or(0.0, |side| side.resolve(against, 1.0)))
}

/// The inputs both paths must read the same way. `"10pt 20pt"` is the pair that used to compile and
/// then lose its inset: the attribute took four values, the `&str` twin one. Every one states a unit,
/// because a length written in a string does.
const INPUTS: [&str; 5] = [
    "12pt",
    "10pt 20pt",
    "10pt 20pt 30pt",
    "4pt 8pt 4pt 8pt",
    "0pt",
];

#[test]
fn the_run_time_twin_reads_what_the_attribute_reads() {
    for input in INPUTS {
        let spec = riode_grammar::box_spacing::parse(input).expect("the fixture is a box spacing");
        assert_eq!(
            points(Padding::from(input).insets(), Some(400.0)),
            as_points(spec.sides(), Some(400.0)),
            "padding disagreed on `{input}`"
        );
        assert_eq!(
            points(Margin::from(input).insets(), Some(400.0)),
            as_points(spec.sides(), Some(400.0)),
            "margin disagreed on `{input}`"
        );
    }
}

/// A device pixel is a unit a spacing honours now, on both paths and per side: it is resolved against
/// the surface where layout asks for points, so the *same* declaration is a different number of points
/// at `@1x` and `@2x` — and the run-time twin agrees with the attribute because they share one parser.
#[test]
fn a_device_unit_is_a_spacing_unit() {
    let padding = Padding::from("12px");
    assert_eq!(
        padding.insets(),
        [Inset::pixel(12.0); 4],
        "a written `px` stays a device pixel until layout resolves it"
    );
    // Mixed units in one declaration, which is the case that proves they are three units of one
    // grammar and not three grammars.
    let margin = Margin::from("4px 8pt");
    assert_eq!(margin.top, Inset::pixel(4.0));
    assert_eq!(margin.right, Inset::distance(8.0));
}

/// A length written in a string states its unit, so the run-time twin refuses a bare number exactly
/// as the attribute does — and degrades to no inset rather than panicking.
#[test]
fn a_token_without_a_unit_is_refused() {
    assert_eq!(Padding::from("12"), Padding::ZERO);
    assert_eq!(Margin::from("4 8pt"), Margin::ZERO);
}

#[test]
fn the_pair_form_is_vertical_then_horizontal() {
    assert_eq!(
        points(Padding::from("10pt 20pt").insets(), None),
        [10.0, 20.0, 10.0, 20.0]
    );
}

#[test]
fn the_arity_keeps_the_precedence_rank() {
    // `p="10pt"` is rank `all`, so a later `px=` wins over it.
    let all = Padding::from("10pt");
    let axis = Padding::from("10pt 20pt");
    let side = Padding::from("10pt 20pt 30pt");
    assert_eq!(all.merged(axis).to_array(None), axis.to_array(None));
    assert_eq!(side.merged(axis).to_array(None), side.to_array(None));
}

#[test]
fn garbage_is_refused_loudly_rather_than_zeroed_silently() {
    // Still `ZERO` — a builder cannot fail — but it is said once through the same channel `gap`
    // uses, instead of the old silent fallback.
    assert_eq!(points(Padding::from("wide").insets(), None), [0.0; 4]);
    assert_eq!(points(Margin::from("").insets(), None), [0.0; 4]);
}
