// Responsibility: Tests for the box-shadow grammar — the three forms, the layered stack, and the two
// limits the stage imposes on it.

use super::*;

fn layer(x: f32, y: f32, blur: f32, spread: Option<f32>, color: Option<&str>) -> Layer {
    Layer {
        x,
        y,
        blur,
        spread,
        color: color.map(str::to_string),
    }
}

fn layers(inset: bool, layers: Vec<Layer>) -> Spec {
    Spec::Layers { inset, layers }
}

#[test]
fn none_is_the_identity() {
    assert_eq!(parse("none"), Ok(Spec::None));
    assert_eq!(parse(" NONE "), Ok(Spec::None));
}

#[test]
fn one_number_is_material_elevation() {
    assert_eq!(parse("4"), Ok(Spec::Elevation(4.0)));
    assert_eq!(parse("0"), Ok(Spec::Elevation(0.0)));
}

#[test]
fn the_css_form_takes_the_colour_as_the_fourth_token() {
    assert_eq!(
        parse("0 8 24 #00000060"),
        Ok(layers(
            false,
            vec![layer(0.0, 8.0, 24.0, None, Some("#00000060"))]
        ))
    );
}

#[test]
fn a_fourth_number_is_a_spread() {
    assert_eq!(
        parse("0 8 24 2"),
        Ok(layers(false, vec![layer(0.0, 8.0, 24.0, Some(2.0), None)]))
    );
    assert_eq!(
        parse("0 8 24 2 #00000060"),
        Ok(layers(
            false,
            vec![layer(0.0, 8.0, 24.0, Some(2.0), Some("#00000060"))]
        ))
    );
}

/// A shadow is laid out, so `pt` is the same length as the bare number and a `px` is refused rather
/// than read as anything.
#[test]
fn units_are_optional_and_never_read_as_zero() {
    let plain = parse("0 8 24").expect("valid");
    let with_units = parse("0pt 8pt 24pt").expect("valid");
    assert_eq!(plain, with_units);
    let error = parse("0 8 wide").unwrap_err();
    assert!(error.message().contains("not a length"), "{error}");
    let device = parse("0px 8px 24px").unwrap_err();
    assert!(device.message().contains("device unit"), "{device}");
}

#[test]
fn inset_leads_the_declaration_and_the_layer() {
    let led = layers(false, vec![layer(0.0, 1.0, 1.0, None, Some("#ffffff1a"))]);
    assert_eq!(parse("inset 0 1 1 #ffffff1a"), Ok(Spec::Layers {
        inset: true,
        layers: vec![layer(0.0, 1.0, 1.0, None, Some("#ffffff1a"))]
    }));
    let _ = led;
    assert_eq!(
        parse("0 1 1 inset #ffffff1a"),
        Ok(Spec::Layers {
            inset: true,
            layers: vec![layer(0.0, 1.0, 1.0, None, Some("#ffffff1a"))]
        })
    );
    let error = parse("inset 0 1 1, inset 0 2 2").unwrap_err();
    assert!(error.message().contains("stated twice"), "{error}");
}

#[test]
fn a_stack_is_layers_and_only_the_first_carries_the_colour() {
    assert_eq!(
        parse("0 2 4 #00000033, 0 8 24"),
        Ok(layers(
            false,
            vec![
                layer(0.0, 2.0, 4.0, None, Some("#00000033")),
                layer(0.0, 8.0, 24.0, None, None),
            ]
        ))
    );
    let error = parse("0 2 4 #00000033, 0 8 24 #00000026").unwrap_err();
    assert!(error.message().contains("one colour per shadow"), "{error}");
}

#[test]
fn a_later_layer_cannot_carry_a_spread() {
    let error = parse("0 2 4, 0 8 24 2").unwrap_err();
    assert!(error.message().contains("carries a spread"), "{error}");
}

#[test]
fn a_layer_with_two_tokens_is_refused() {
    let error = parse("0 8").unwrap_err();
    assert!(error.message().contains("three tokens at least"), "{error}");
}

#[test]
fn a_sixth_token_is_one_too_many() {
    let error = parse("0 8 24 2 #00000060 extra").unwrap_err();
    assert!(error.message().contains("at most five tokens"), "{error}");
}

#[test]
fn the_empty_declaration_says_what_a_shadow_is() {
    let error = parse("  ").unwrap_err();
    assert!(error.message().contains("at least a length"), "{error}");
}

#[test]
fn a_fifth_token_that_is_neither_length_nor_colour_is_a_colour_by_rule() {
    // Each consumer resolves the token into its own colour type, so the token travels verbatim —
    // `black` is checked by the colour grammar here and built on the other side.
    assert_eq!(
        parse("0 8 24 2 black"),
        Ok(layers(false, vec![layer(0.0, 8.0, 24.0, Some(2.0), Some("black"))]))
    );
}

#[test]
fn a_fourth_token_that_is_not_a_colour_is_refused_at_the_literal() {
    // `#00000` is five digits: not a length, and not a colour either. The loose test — "the fourth
    // token is the colour when it is not a number" — accepted it, and the shadow then resolved to
    // the fallback colour at run time instead of failing here.
    let error = parse("0 8 24 #00000").unwrap_err();
    assert!(error.message().contains("not a colour"), "{error}");
}

#[test]
fn a_fifth_token_that_is_not_a_colour_is_refused_at_the_literal() {
    for input in ["0 8 24 2 #00000", "0 8 24 2 noir", "0 8 24 2 #12345", "0 8 24 2 #gggggg"] {
        let error = parse(input).unwrap_err();
        assert!(error.message().contains("not a colour"), "{input}: {error}");
    }
}

#[test]
fn the_six_words_are_colours_and_the_shorthands_still_are() {
    for input in ["0 8 24 white", "0 8 24 #abc", "0 8 24 #abcd", "0 8 24 2 transparent"] {
        assert!(parse(input).is_ok(), "{input} should parse");
    }
}
