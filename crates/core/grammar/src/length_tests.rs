// Responsibility: Proof that a stated dimension keeps its unit, resolves against the scale factor, and
// is refused where a device unit would make layout depend on the display.

use super::{layout, parse, Bare, Measure, MeasureError};
use super::Finite;

fn points(value: f32) -> Finite {
    Finite::new(value).expect("a fixture is finite")
}

#[test]
fn a_bare_number_takes_the_property_s_own_unit() {
    // A width and a stroke are the same text and two different dimensions, which is the whole reason
    // the caller states the kind instead of the parser guessing.
    assert_eq!(Measure::parse("8", Bare::Layout), Ok(Measure::Points(points(8.0))));
    assert_eq!(Measure::parse("8", Bare::Paint), Ok(Measure::Pixels(points(8.0))));
}

#[test]
fn the_suffix_overrides_the_property_s_default() {
    for suffix in ["pt", " px", "pt "] {
        let text = format!("12{suffix}");
        let parsed = Measure::parse(&text, Bare::Layout).expect("a stated dimension");
        assert_eq!(!parsed.is_device(), suffix.trim() == "pt", "{text}");
    }
    assert_eq!(
        Measure::parse("1px", Bare::Layout),
        Ok(Measure::Pixels(points(1.0)))
    );
    assert_eq!(
        Measure::parse("1pt", Bare::Paint),
        Ok(Measure::Points(points(1.0)))
    );
}

#[test]
fn a_device_unit_is_one_surface_pixel_at_every_scale() {
    let one_pixel = Measure::Pixels(points(1.0));
    // `1px` is `1 / dsf` pt, which is the number that makes it one pixel rather than a small box.
    assert_eq!(one_pixel.points(1.0), 1.0);
    assert_eq!(one_pixel.points(1.5), 1.0 / 1.5);
    assert_eq!(one_pixel.points(2.0), 0.5);
    // ...and the same rule is one pixel wide in the surface at every scale.
    assert_eq!(one_pixel.pixels(1.0), 1.0);
    assert_eq!(one_pixel.pixels(1.5), 1.0);
    assert_eq!(one_pixel.pixels(2.0), 1.0);
}

#[test]
fn a_layout_unit_does_not_move_when_the_scale_does() {
    let sixteen_points = Measure::Points(points(16.0));
    assert_eq!(sixteen_points.points(1.0), 16.0);
    assert_eq!(sixteen_points.points(2.0), 16.0);
    assert_eq!(sixteen_points.pixels(2.0), 32.0);
}

#[test]
fn a_nonsense_scale_resolves_as_one_rather_than_dividing_by_zero() {
    let one_pixel = Measure::Pixels(points(1.0));
    for scale in [0.0, -2.0, f32::NAN, f32::INFINITY] {
        assert_eq!(one_pixel.points(scale), 1.0, "{scale}");
        assert_eq!(one_pixel.pixels(scale), 1.0, "{scale}");
    }
}

#[test]
fn a_device_unit_is_refused_where_a_box_is_laid_out() {
    let pixel_width = Measure::parse("8px", Bare::Layout).expect("the value parses");
    assert_eq!(pixel_width.laid_out(), None);
    assert_eq!(
        Measure::parse("8pt", Bare::Layout).and_then(|size| Ok(size.laid_out())),
        Ok(Some(points(8.0)))
    );
}

#[test]
fn a_value_that_is_not_a_length_says_which_part_was_wrong() {
    // A sign is carried, not refused: `-8` is an offset in `Place` and a nonsense width, and the unit
    // grammar has no property to ask which it is. What is refused is a number that is not one.
    assert_eq!(Measure::parse("-4", Bare::Layout), Ok(Measure::Points(points(-4.0))));
    assert_eq!(Measure::parse("auto", Bare::Layout), Err(MeasureError::NotALength));
    assert_eq!(Measure::parse("8%", Bare::Layout), Err(MeasureError::UnknownUnit));
    assert_eq!(Measure::parse("8em", Bare::Layout), Err(MeasureError::UnknownUnit));
    assert_eq!(Measure::parse("", Bare::Layout), Err(MeasureError::NotALength));
}

#[test]
fn the_layout_door_names_the_fix_when_a_device_unit_is_refused() {
    assert_eq!(layout("8", "a width"), Ok(8.0));
    assert_eq!(layout("8pt", "a width"), Ok(8.0));

    let refused = layout("8px", "a width").expect_err("a device unit is not a width");
    let message = refused.message();
    assert!(message.contains("pt"), "{message}");
    assert!(message.contains("device unit"), "{message}");
    assert!(message.contains("a width"), "{message}");
}

#[test]
fn a_painted_property_takes_the_device_unit_the_layout_refuses() {
    // The same text, and the two doors disagree on purpose: a stroke's width may be a device unit,
    // because it is resolved against the surface rather than arranged against its siblings.
    assert_eq!(parse("1px", Bare::Paint, "a width"), Ok(Measure::Pixels(points(1.0))));
    assert!(parse("1em", Bare::Paint, "a width").is_err());
}
