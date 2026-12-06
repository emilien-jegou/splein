// Responsibility: The phase grammar's tests — every word, the two timing words, and the
// declarations that must be refused rather than silently doing nothing.

use super::{parse, Curve, Finite, Targets};

/// The parsed target values, as the grammar types them: a test compares the
/// number the author wrote, so it converts at the edge rather than inside.
fn finite(value: Option<f32>) -> Option<Finite> {
    value.and_then(Finite::new)
}

fn targets(opacity: Option<f32>, x: Option<f32>, y: Option<f32>) -> Targets {
    Targets {
        opacity: finite(opacity),
        x: finite(x),
        y: finite(y),
        ..Targets::default()
    }
}

/// A phase's duration and curve, compared as the numbers an author wrote.
fn ease_of(spec: &super::Spec) -> Option<(f32, Curve)> {
    spec.ease.map(|(secs, curve)| (secs.get(), curve))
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
    assert_eq!(ease_of(&spec), Some((0.15, Curve::Out)));
    assert_eq!(spec.stagger.map(Finite::get), Some(0.04));
}

/// `ease 0.2` with no curve is linear — and it must not swallow a following
/// axis word while looking for one.
#[test]
fn a_bare_ease_takes_the_next_axis_word_not_a_curve() {
    let spec = parse("ease 0.2 y 20").expect("ease then an axis");
    assert_eq!(ease_of(&spec), Some((0.2, Curve::Linear)));
    assert_eq!(spec.targets.y.map(Finite::get), Some(20.0));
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
        let spec = parse(&declaration).expect(word);
        assert_eq!(ease_of(&spec), Some((0.2, curve)));
    }
}

/// Alpha outside the range is a fraction of it, not an error: the engine's own
/// builder clamps, and refusing `opacity 100` would be a grammar stricter than
/// the value type it lowers to.
#[test]
fn opacity_is_clamped() {
    assert_eq!(
        parse("opacity 100").unwrap().targets.opacity.map(Finite::get),
        Some(1.0)
    );
    assert_eq!(
        parse("opacity -3").unwrap().targets.opacity.map(Finite::get),
        Some(0.0)
    );
}

/// The scale word is an axis like the others, and it is the one an author
/// reaches for first after opacity: a card that pops in slightly small.
#[test]
fn the_scale_word_sizes_the_box() {
    let spec = parse("opacity 0 scale 0.9").expect("a scaled entrance");
    assert_eq!(spec.targets.scale.map(Finite::get), Some(0.9));
    assert_eq!(spec.targets.opacity.map(Finite::get), Some(0.0));
    // It reads from a scroll timeline too — same word, no clock involved.
    let scrubbed = super::parse_scrubbed("scale 1.04").expect("a scrubbed scale");
    assert_eq!(scrubbed.scale.map(Finite::get), Some(1.04));
}

/// A factor of zero collapses the box through itself — refused, with the word
/// the author wanted.
#[test]
fn a_collapsing_scale_is_refused() {
    for declaration in ["scale 0", "scale -1"] {
        let error = parse(declaration).expect_err(declaration);
        assert!(
            error.to_string().contains("a factor above 0"),
            "says how to fix it: {error}"
        );
    }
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

/// A delay that is not a number is not a delay. `NaN` passes every inequality
/// test — `NaN < 0.0` is false — so the old check accepted it and the enter
/// timer then waited for `elapsed >= NaN`, which never comes: the node stayed
/// registered as an enterer for the life of the app. The type refuses it now,
/// in the same place every other duration is read.
#[test]
fn a_non_finite_stagger_is_refused() {
    for declaration in ["opacity 0 stagger nan", "opacity 0 stagger inf"] {
        let error = parse(declaration).expect_err(declaration);
        assert!(
            error.message().contains("not a duration"),
            "`{declaration}` names the word: {error}"
        );
    }
    for declaration in ["opacity 0 ease nan", "opacity 0 ease inf"] {
        assert!(parse(declaration).is_err(), "`{declaration}` is not a glide");
    }
    for declaration in ["opacity nan", "y inf", "scale nan"] {
        assert!(parse(declaration).is_err(), "`{declaration}` is not a value");
    }
}
