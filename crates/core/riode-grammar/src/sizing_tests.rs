// Responsibility: The size grammar's tests — the three keywords, the five units as ratios, the `px`
// suffix that used to panic the run-time reader, and the refusals.

use super::{parse, Spec};

#[test]
fn the_three_keywords_parse() {
    assert_eq!(parse("fill").expect("fill"), Spec::Fill);
    assert_eq!(parse("stretch").expect("stretch"), Spec::Fill, "CSS's name");
    assert_eq!(parse("fit").expect("fit"), Spec::Fit);
    assert_eq!(parse("fold").expect("fold"), Spec::Fold);
    assert_eq!(parse("fill-min").expect("fill-min"), Spec::Fold);
    // The kit's normalize rule: separators and case do not matter.
    assert_eq!(parse("Fill_Min").expect("any case"), Spec::Fold);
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

/// The divergence this grammar closes: `w="100px"` compiled, and `Size::from("100px")` panicked.
#[test]
fn a_px_suffix_is_a_fixed_size() {
    assert_eq!(parse("100px").expect("suffixed"), Spec::Fixed(100.0));
    assert_eq!(parse(" 24px ").expect("trimmed"), Spec::Fixed(24.0));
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
