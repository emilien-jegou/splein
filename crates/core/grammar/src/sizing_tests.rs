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
    assert_eq!(parse("100").expect("px"), Spec::Fixed(100.0));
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
    assert_eq!(parse(" 24pt ").expect("trimmed"), Spec::Fixed(24.0));
    assert_eq!(parse("100").expect("bare"), Spec::Fixed(100.0));

    let error = parse("100px").expect_err("a size cannot be a device unit");
    assert!(error.message().contains("device unit"), "{error}");
    assert!(error.message().contains("pt"), "the refusal names the fix: {error}");
}

#[test]
fn a_negative_size_parses() {
    // A negative size is the layout pass's business, not the grammar's: it reads as an offset in
    // some layout modes, and refusing it here would be a rule no stylesheet has.
    assert_eq!(parse("-8").expect("negative"), Spec::Fixed(-8.0));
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
        parse("min(100%, 600)").expect("min"),
        Spec::Min {
            size: Box::new(Spec::Percent(1.0)),
            bound: 600.0
        }
    );
    // `min`/`max` are symmetric, as they are in CSS: the pixel operand is the bound wherever it sits.
    assert_eq!(
        parse("max(200, 30%)").expect("max"),
        Spec::Max {
            size: Box::new(Spec::Percent(0.3)),
            bound: 200.0
        }
    );
    assert_eq!(
        parse("max(30%, 200)").expect("the other order is the same box"),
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
        parse("min(fill(2), 600)").expect("a bare number is a point"),
        Spec::Min {
            size: Box::new(Spec::Fill { weight: 2 }),
            bound: 600.0
        }
    );
    assert_eq!(
        parse("max(auto, 80)").expect("so is the unstated one"),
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
