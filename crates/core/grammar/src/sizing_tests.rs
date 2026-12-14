// Responsibility: The size grammar's tests — the three keywords, the five units as ratios, the `px`
// suffix that used to panic the run-time reader, and the refusals.

use super::{parse, Spec};

#[test]
fn the_three_keywords_parse() {
    assert_eq!(parse("fill").expect("fill"), Spec::Fill { weight: 1 });
    assert_eq!(
        parse("stretch").expect("stretch"),
        Spec::Fill { weight: 1 },
        "CSS's name"
    );
    assert_eq!(parse("fit").expect("fit"), Spec::Fit);
    assert_eq!(
        parse("auto").expect("auto"),
        Spec::Auto,
        "the unstated size, which an arm writes to give one back"
    );
    assert_eq!(parse("fold").expect("fold"), Spec::Fold);
    assert_eq!(parse("fill-min").expect("fill-min"), Spec::Fold);
    // The kit's normalize rule: separators and case do not matter.
    assert_eq!(parse("Fill_Min").expect("any case"), Spec::Fold);
}

/// The weighted spelling: one fact, one attribute. `fill` is `fill(1)`, and a weight is a whole
/// number from 1 — half a share is not something the allocator can honour.
#[test]
fn a_weighted_fill_states_its_share() {
    assert_eq!(parse("fill(1)").expect("fill(1)"), parse("fill").expect("fill"));
    assert_eq!(parse("fill(2)").expect("fill(2)"), Spec::Fill { weight: 2 });
    assert_eq!(
        parse("stretch(3)").expect("the CSS name takes a weight too"),
        Spec::Fill { weight: 3 }
    );
    for value in ["fill(0)", "fill(2.5)", "fill()", "fill(-1)"] {
        let error = parse(value).expect_err(&format!("`{value}` is refused"));
        assert!(
            error.message().contains("weight") || error.message().contains("not a size"),
            "`{value}`: {error}"
        );
    }
}

#[test]
fn every_unit_stores_a_ratio() {
    assert_eq!(parse("100pt").expect("px"), Spec::Fixed(100.0));
    assert_eq!(parse("50%").expect("percent"), Spec::Percent(0.5));
    assert_eq!(parse("50vw").expect("vw"), Spec::Vw(0.5));
    assert_eq!(parse("60vh").expect("vh"), Spec::Vh(0.6));
    assert_eq!(parse("80vmin").expect("vmin"), Spec::Vmin(0.8));
    assert_eq!(parse("80vmax").expect("vmax"), Spec::Vmax(0.8));
}

/// A size is laid out, so `100` and `100pt` are the same box and `100px` is refused rather than
/// converted — the one place the unit model says no.
#[test]
fn a_size_takes_points_and_refuses_a_device_unit() {
    assert_eq!(parse("100pt").expect("suffixed"), Spec::Fixed(100.0));
    assert_eq!(parse("24pt").expect("trimmed"), Spec::Fixed(24.0));
    assert_eq!(parse("100pt").expect("bare"), Spec::Fixed(100.0));

    let error = parse("100px").expect_err("a size cannot be a device unit");
    assert!(error.message().contains("device unit"), "{error}");
    assert!(error.message().contains("pt"), "the refusal names the fix: {error}");
}

#[test]
fn a_negative_size_parses() {
    // A negative size is the layout pass's business, not the grammar's: it reads as an offset in
    // some layout modes, and refusing it here would be a rule no stylesheet has.
    assert_eq!(parse("-8pt").expect("negative"), Spec::Fixed(-8.0));
}

#[test]
fn a_refusal_names_the_vocabulary() {
    for value in ["", "wide", "50%px"] {
        let error = parse(value).expect_err(&format!("`{value}` is refused"));
        assert!(
            error.message().contains("fill") || error.message().contains("not a number"),
            "`{value}`: {error}"
        );
    }
    let error = parse("vmin").expect_err("a unit needs a number");
    assert!(error.message().contains("not a number"), "{error}");
}

/// A bounded size: the size, then the pixel bound it may not cross. The bound is a **length in px**
/// and nothing else — a percentage has no value to compare against until the space is allocated, and
/// a weighted size that is bounded is `clamp(floor, fill, ceiling)`.
#[test]
fn a_bound_states_one_side_of_a_size() {
    assert_eq!(
        parse("min(100%, 600pt)").expect("min"),
        Spec::Min {
            size: Box::new(Spec::Percent(1.0)),
            bound: 600.0
        }
    );
    // `min`/`max` are symmetric, as they are in CSS: the pixel operand is the bound wherever it sits.
    assert_eq!(
        parse("max(200pt, 30%)").expect("max"),
        Spec::Max {
            size: Box::new(Spec::Percent(0.3)),
            bound: 200.0
        }
    );
    assert_eq!(
        parse("max(30%, 200pt)").expect("the other order is the same box"),
        Spec::Max {
            size: Box::new(Spec::Percent(0.3)),
            bound: 200.0
        }
    );
    // The bound is a length in points like every other length here, and the size may be any word.
    assert_eq!(
        parse("min(fill(2), 600pt)").expect("a weighted size is a size"),
        Spec::Min {
            size: Box::new(Spec::Fill { weight: 2 }),
            bound: 600.0
        }
    );
    assert_eq!(
        parse("min(fill(2), 600pt)").expect("a bare number is a point"),
        Spec::Min {
            size: Box::new(Spec::Fill { weight: 2 }),
            bound: 600.0
        }
    );
    assert_eq!(
        parse("max(auto, 80pt)").expect("so is the unstated one"),
        Spec::Max {
            size: Box::new(Spec::Auto),
            bound: 80.0
        }
    );
}

#[test]
fn a_bound_refuses_a_moving_one_and_a_missing_one() {
    for (value, expected) in [
        ("min(100%)", "two arguments"),
        ("min(100%, 600, 800)", "two arguments"),
        ("min(100%, )", "two arguments"),
        ("min(100%, 50%)", "pixel length"),
        ("min(fill, fit)", "pixel length"),
        ("max(30%, wide)", "is not a size"),
    ] {
        let error = parse(value).expect_err(&format!("`{value}` is refused"));
        assert!(
            error.message().contains(expected),
            "`{value}` should name `{expected}`: {error}"
        );
    }
}

/// Every declared keyword is a size the parser reads, so a completion can offer the table itself.
#[test]
fn every_declared_keyword_parses() {
    for word in super::KEYWORDS {
        assert!(super::parse(word).is_ok(), "`w=\"{word}\"` is refused");
    }
}

/// Both bounds at once: `clamp(floor, size, ceiling)`.
///
/// The word exists because a *weighted* size needs both ends and `min`/`max` can only state one:
/// `clamp(240, fill, 480)` is a share that never goes under 240 nor over 480. Unlike `min`/`max` the
/// order is the meaning — the middle is the size — so it is the one place an argument position says
/// which argument it is.
#[test]
fn clamp_states_both_bounds() {
    assert_eq!(
        parse("clamp(240pt, fill, 480pt)").expect("clamp"),
        Spec::Clamp {
            floor: 240.0,
            size: Box::new(Spec::Fill { weight: 1 }),
            ceiling: 480.0,
        }
    );
    // The middle is any size, and the ends are lengths like every other length here.
    assert_eq!(
        parse("clamp(120pt, fit(max), 320pt)").expect("a bound positions the ends only"),
        Spec::Clamp {
            floor: 120.0,
            size: Box::new(Spec::FitMax),
            ceiling: 320.0,
        }
    );
}

#[test]
fn clamp_refuses_the_shapes_it_cannot_mean() {
    for (raw, expected) in [
        ("clamp(240pt, fill)", "takes three arguments"),
        ("clamp(0%, fill, 480pt)", "have to be lengths"),
        ("clamp(240pt, fill, 480px)", "have to be lengths"),
        ("clamp(480pt, fill, 240pt)", "above its ceiling"),
    ] {
        let error = parse(raw).expect_err(raw);
        assert!(
            error.message().contains(expected),
            "`{raw}` should say {expected}: {error}"
        );
    }
}

/// One `clamp`, two grammars, one policy.
///
/// A `w=` and a `cols=` both read the word, and the reason they can is that both bounds go through
/// the same length door (`length::laid_out`). That is worth a test rather than a sentence: a size and
/// a track are the two places a bound is written, and a policy that drifted in one of them would be
/// invisible until someone wrote `px` in a track and got a different answer than in a width.
#[test]
fn clamp_means_the_same_thing_in_a_size_and_in_a_track() {
    let sizing = parse("clamp(120pt, fill, 480pt)").expect("the size grammar reads it");
    let spec = crate::track::parse_one("clamp(120pt, fill, 480pt)").expect("so does the track");
    let bounds = match (sizing, spec) {
        (Spec::Clamp { floor, ceiling, .. }, track) => (floor, ceiling, track),
        other => panic!("expected a clamp, got {other:?}"),
    };
    assert_eq!((bounds.0, bounds.1), (120.0, 480.0), "the ends are the same lengths");

    // And the same two refusals, in both: a device unit, and a bound that is not a number.
    for raw in ["clamp(120px, fill, 480pt)", "clamp(10%, fill, 480pt)"] {
        assert!(parse(raw).is_err(), "a size must refuse `{raw}`");
        assert!(
            crate::track::parse_one(raw).is_err(),
            "a track must refuse `{raw}` too, or the two grammars disagree"
        );
    }
}
