// Responsibility: The stroke grammars' tests — the width/colour/gap arities, the two defaults, and
// the `px` and colour-word spellings the two props now share with every other paint prop.

use super::{parse, parse_outset, Spec};
use riode_grammar::colour::{Hex, Named};

/// A parsed spec, for the shorter assertions below.
fn inset(input: &str) -> Spec {
    parse(input).expect("a stroke parses")
}

fn outset(input: &str) -> Spec {
    parse_outset(input).expect("an outline parses")
}

#[test]
fn an_inset_stroke_is_a_width_and_an_optional_colour() {
    assert_eq!(
        inset("1 #FFFFFF14"),
        Spec {
            width: 1.0,
            colour: riode_grammar::colour::Spec::Hex(Hex {
                value: 0xFFFFFF14,
                has_alpha: true,
            }),
            gap: 0.0,
        }
    );
    // No colour is black — CSS's initial `border-color`.
    let bare = inset("2");
    assert_eq!((bare.width, bare.colour), (2.0, riode_grammar::colour::Spec::Named(Named::Black)));
    // `px`, like every other length in the DSL.
    assert_eq!(inset("1px white").width, 1.0);
}

/// The word `fill` accepts is the word `stroke` accepts: the three paint props read one colour
/// grammar, and the failure this replaces was `fill="white"` compiling while `stroke="1 white"`
/// refused it.
#[test]
fn a_colour_word_means_the_same_in_every_paint_prop() {
    assert_eq!(inset("1 white").colour, riode_grammar::colour::Spec::Named(Named::White));
    assert_eq!(outset("2 red").colour, riode_grammar::colour::Spec::Named(Named::Red));
    assert_eq!(
        inset("1 #f80").colour,
        riode_grammar::colour::Spec::Hex(Hex {
            value: 0xFF8800,
            has_alpha: false,
        }),
        "the three-digit form expands"
    );
}

#[test]
fn an_outset_ring_takes_a_gap_and_defaults_it_to_zero() {
    assert_eq!(outset("2 #6366F1 2").gap, 2.0);
    assert_eq!(outset("2 #6366F1").gap, 0.0, "a ring on the box's edge");
    assert_eq!(outset("2px #6366F1 2px").gap, 2.0);
}

#[test]
fn a_stroke_does_not_take_the_outline_gap() {
    let error = parse("1 white 2").expect_err("a stroke has no gap");
    assert!(error.message().contains("outline"), "{error}");
}

/// An outline's colour is required where a stroke's is not: a ring with no colour is a ring nobody
/// can see.
#[test]
fn an_outline_needs_its_colour() {
    let error = parse_outset("2").expect_err("no colour");
    assert!(error.message().contains("`<width> <colour> [gap]`"), "{error}");
}

#[test]
fn a_refusal_names_the_token_that_was_wrong() {
    let error = parse("").expect_err("nothing");
    assert!(error.message().contains("stroke"), "{error}");
    let error = parse("wide").expect_err("not a number");
    assert!(error.message().contains("`wide` is not a width"), "{error}");
    let error = parse("1 notacolour").expect_err("not a colour");
    assert!(error.message().contains("not a colour"), "{error}");
    let error = parse("1 white 2 3").expect_err("too many words");
    assert!(error.message().contains("one word too many"), "{error}");
}
