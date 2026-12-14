// Responsibility: The stroke grammars' tests — the width/colour/gap arities, the two defaults, and
// the `px` and colour-word spellings the two props now share with every other paint prop.

use super::{parse, parse_outset, Spec};
use riode_grammar::colour::{Hex, Named};
use riode_grammar::{Bare, Measure};

/// One device pixel, the unit a stroke's bare number is.
fn px(value: f32) -> Measure {
    Measure::parse(&value.to_string(), Bare::Pixels).expect("a bare number is a device unit")
}

/// One point, the unit a `pt` suffix states.
fn pt(value: f32) -> Measure {
    Measure::parse(&format!("{value}pt"), Bare::Pixels).expect("a stated point")
}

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
            width: px(1.0),
            colour: riode_grammar::colour::Spec::Hex(Hex {
                value: 0xFFFFFF14,
                has_alpha: true,
            }),
            gap: Measure::ZERO,
        }
    );
    // No colour is black — CSS's initial `border-color`.
    let bare = inset("2");
    assert_eq!((bare.width, bare.colour), (px(2.0), riode_grammar::colour::Spec::Named(Named::Black)));
    // `px`, like every other length in the DSL.
    assert_eq!(inset("1px white").width, px(1.0));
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
    assert_eq!(outset("2 #6366F1 2").gap, px(2.0));
    assert_eq!(outset("2 #6366F1").gap, Measure::ZERO, "a ring on the box's edge");
    assert_eq!(outset("2px #6366F1 2px").gap, px(2.0));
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

#[test]
fn a_stated_point_is_not_a_bare_pixel() {
    // The unit is kept, not thrown away: these two parse to different values, which is the whole
    // point of the change — at `@1x` they paint alike, and on a 2x surface `1pt` is two pixels wider
    // than `1px`. Resolving them against the surface is the sink's job (`roadmap/units.md` p2).
    assert_eq!(inset("1pt").width, pt(1.0));
    assert_eq!(inset("1").width, px(1.0));
    assert_ne!(inset("1pt").width, inset("1").width);
}

/// A dash on a box is refused by **name**, with the sentence naming the tag that can draw it.
///
/// The alternative — silently ignoring the clause — is what the `<vec>` door did before both read one
/// grammar: `stroke="1 #fff dash(4 2)"` in a view compiled and painted a solid line.
#[test]
fn a_box_stroke_refuses_the_path_clauses() {
    for written in ["1 #fff dash(4 2)", "1 cap(round)", "1 #fff dash(4 2) offset(2)"] {
        let error = parse(written).expect_err("a box's stroke cannot dash");
        assert!(error.message().contains("`<vec>`"), "{written}: {error}");
        assert!(error.message().contains("dash(4 2)"), "{written}: {error}");
    }
    let error = parse_outset("1 #fff dash(4 2)").expect_err("a ring cannot dash either");
    assert!(error.message().contains("`<vec>`"), "{error}");
    // A word this grammar owns still gets its own sentence, not the path one.
    let error = parse("1 white 2").expect_err("a stroke has no gap");
    assert!(error.message().contains("outline"), "{error}");
}
