// Responsibility: The phase grammar's tests — every word, the two timing words, and the
// declarations that must be refused rather than silently doing nothing.

use super::{parse, Curve, Targets};

fn targets(opacity: Option<f32>, x: Option<f32>, y: Option<f32>) -> Targets {
    Targets { opacity, x, y }
}

#[test]
fn the_axes_and_their_values() {
    let spec = parse("opacity 0 y -20").expect("a two-axis declaration");
    assert_eq!(spec.targets, targets(Some(0.0), None, Some(-20.0)));
    assert_eq!(spec.ease, None);
    assert_eq!(spec.stagger, None);
}

/// The whole vocabulary in one declaration — the shape an author writes once and
/// stops thinking about.
#[test]
fn every_word_in_one_declaration() {
    let spec = parse("opacity 0 x 8 y -20 ease 150ms out stagger 0.04").expect("the full grammar");
    assert_eq!(spec.targets, targets(Some(0.0), Some(8.0), Some(-20.0)));
    assert_eq!(spec.ease, Some((0.15, Curve::Out)));
    assert_eq!(spec.stagger, Some(0.04));
}

/// `ease 0.2` with no curve is linear — and it must not swallow a following
/// axis word while looking for one.
#[test]
fn a_bare_ease_takes_the_next_axis_word_not_a_curve() {
    let spec = parse("ease 0.2 y 20").expect("ease then an axis");
    assert_eq!(spec.ease, Some((0.2, Curve::Linear)));
    assert_eq!(spec.targets.y, Some(20.0));
}

#[test]
fn every_curve_word() {
    for (word, curve) in [
        ("linear", Curve::Linear),
        ("in", Curve::In),
        ("out", Curve::Out),
        ("inout", Curve::InOut),
    ] {
        let declaration = format!("opacity 0 ease 0.2 {word}");
        assert_eq!(parse(&declaration).expect(word).ease, Some((0.2, curve)));
    }
}

/// Alpha outside the range is a fraction of it, not an error: the engine's own
/// builder clamps, and refusing `opacity 100` would be a grammar stricter than
/// the value type it lowers to.
#[test]
fn opacity_is_clamped() {
    assert_eq!(parse("opacity 100").unwrap().targets.opacity, Some(1.0));
    assert_eq!(parse("opacity -3").unwrap().targets.opacity, Some(0.0));
}

/// The declaration that targets nothing is not a declaration.
#[test]
fn a_declaration_without_a_target_is_refused() {
    for bad in ["", "ease 0.2", "stagger 0.04"] {
        let error = parse(bad).expect_err(bad);
        assert!(
            error.message().contains("targets nothing"),
            "{bad}: {error}"
        );
    }
}

#[test]
fn an_unknown_word_names_the_vocabulary() {
    let error = parse("opacity 0 zoom 2").expect_err("zoom is not an axis");
    assert!(error.message().contains("not a phase axis"), "{error}");
    assert!(error.message().contains("opacity"), "{error}");
}

#[test]
fn a_missing_or_unparseable_value_is_refused() {
    assert!(parse("opacity").is_err(), "a word with no value");
    assert!(parse("opacity oops").is_err(), "a value that is not a number");
    assert!(parse("ease").is_err(), "`ease` with no duration");
    assert!(parse("stagger x").is_err(), "`stagger` with no duration");
}

/// The offset points at the token that failed, not at the start of the string:
/// that is the whole reason the error carries one.
#[test]
fn the_error_points_at_the_offending_token() {
    let error = parse("opacity 0 y oops").expect_err("bad y");
    assert_eq!(error.at(), 12, "{error}");
}
