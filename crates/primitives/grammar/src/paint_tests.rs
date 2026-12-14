// Responsibility: The paint grammar's tests — a colour, both gradient forms, the spread rule, the
// angle table, and the material list that nothing else in the DSL has.

use super::{parse, Material, Stop};
use riode_grammar::colour::{Hex, Named, Spec};

fn one(input: &str) -> Material {
    let materials = parse(input).expect("a material parses");
    assert_eq!(materials.len(), 1, "one material: {input}");
    materials[0].clone()
}

fn white() -> Spec {
    Spec::Named(Named::White)
}

fn black() -> Spec {
    Spec::Named(Named::Black)
}

#[test]
fn a_colour_is_a_material() {
    assert_eq!(one("white"), Material::Colour(white()));
    assert_eq!(
        one("#101014"),
        Material::Colour(Spec::Hex(Hex {
            value: 0x101014,
            has_alpha: false
        }))
    );
}

#[test]
fn a_linear_gradient_takes_an_angle_and_spreads_bare_stops() {
    assert_eq!(
        one("linear-gradient(90deg, black, white)"),
        Material::Linear {
            angle: 90.0,
            stops: vec![
                Stop {
                    at: 0.0,
                    colour: black()
                },
                Stop {
                    at: 1.0,
                    colour: white()
                },
            ],
        }
    );
    // Three bare stops land at 0, 0.5 and 1; a positioned one keeps its place.
    let three = one("linear-gradient(90deg, black, white, black)");
    let Material::Linear { stops, .. } = three else {
        panic!("a gradient")
    };
    assert_eq!(stops.iter().map(|stop| stop.at).collect::<Vec<_>>(), vec![0.0, 0.5, 1.0]);
    // Both stop orders: the DSL's (`<fraction> <colour>`) and CSS's (`<colour> <fraction>`).
    for written in ["linear-gradient(90deg, 0.2 red, blue)", "linear-gradient(90deg, red 20%, blue)"] {
        let positioned = one(written);
        let Material::Linear { stops, .. } = positioned else {
            panic!("a gradient")
        };
        assert_eq!(stops[0].at, 0.2, "{written}");
        assert_eq!(stops[0].colour, Spec::Named(Named::Red), "{written}");
        assert_eq!(stops[1].at, 1.0, "{written}");
    }
}

/// The four side words are the four angles, and a half-turn is written both ways.
#[test]
fn an_angle_is_degrees_or_a_side() {
    for (written, degrees) in [
        ("to top", 0.0),
        ("to right", 90.0),
        ("to bottom", 180.0),
        ("to left", 270.0),
        ("90deg", 90.0),
        ("22.5deg", 22.5),
    ] {
        let value = one(&format!("linear-gradient({written}, black, white)"));
        let Material::Linear { angle, .. } = value else {
            panic!("a gradient")
        };
        assert_eq!(angle, degrees, "{written}");
    }
}

#[test]
fn a_radial_gradient_takes_a_radius_and_a_centre() {
    assert_eq!(
        one("radial-gradient(circle 64pt at 0.5 0.5, black, white)"),
        Material::Radial {
            radius: 64.0,
            centre: (0.5, 0.5),
            stops: vec![
                Stop {
                    at: 0.0,
                    colour: black()
                },
                Stop {
                    at: 1.0,
                    colour: white()
                },
            ],
        }
    );
    // The `circle` keyword is optional, `32pt` is the same radius as `32`, and `50%` is the same
    // fraction as `0.5`.
    let value = one("radial-gradient(32pt at 50% 0.25, black, white)");
    let Material::Radial {
        radius, centre, ..
    } = value
    else {
        panic!("a gradient")
    };
    assert_eq!((radius, centre), (32.0, (0.5, 0.25)));
}

/// The list is why this grammar exists: no other prop layers materials.
#[test]
fn a_top_level_comma_list_is_a_material_list() {
    let materials = parse("#101014, linear-gradient(90deg, black, white)").expect("a list");
    assert_eq!(materials.len(), 2);
    assert_eq!(materials[0], Material::Colour(Spec::Hex(Hex { value: 0x101014, has_alpha: false })));
    assert!(matches!(materials[1], Material::Linear { .. }));
}

#[test]
fn a_comma_inside_a_gradient_stays_inside_it() {
    // The split tracks parenthesis depth, so one gradient with two stops is one material.
    assert!(matches!(one("linear-gradient(90deg, black, white)"), Material::Linear { .. }));
}

#[test]
fn a_refusal_names_what_to_write() {
    let error = parse("linear-gradient(45, black, white)").expect_err("not an angle");
    assert!(error.message().contains("deg"), "{error}");
    let error = parse("linear-gradient(90deg)").expect_err("no stops");
    assert!(error.message().contains("at least one stop"), "{error}");
    let error = parse("radial-gradient(ellipse 64 at 0.5 0.5, black, white)")
        .expect_err("an ellipse is not drawn");
    assert!(error.message().contains("Ellipses"), "{error}");
    let error = parse("rgb(1, 0, 0)").expect_err("not a colour spelling");
    assert!(error.message().contains("not a paint"), "{error}");
    assert!(parse("").is_err());
    // A stop past the end is a typo, not a gradient.
    let error = parse("linear-gradient(90deg, red 2, blue)").expect_err("out of range");
    assert!(error.message().contains("not a stop colour"), "{error}");
}
