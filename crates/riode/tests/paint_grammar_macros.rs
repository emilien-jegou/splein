// Responsibility: Pins the paint grammars' build-time values — `fill`, `stroke`, `outline`,
// `shadow` — against the runtime readers of the same words.

#![allow(dead_code)]

use riode::foundation::Measure;
use riode::prelude::*;

/// A device-pixel length, spelled the way the grammar spells it.
fn pixels(value: f32) -> riode::foundation::Measure {
    use riode::foundation::{Finite, Measure};
    Measure::Pixels(Finite::constant(value))
}

/// The short hex form: `Color::from("#abc")` always accepted it, `fill="#abc"`
/// did not — the literal grammar was the narrower of the two. It is the
/// authority, so it learned the spelling instead of the runtime losing it.
#[test]
fn the_short_hex_form_is_one_grammar() {
    let via_macro: Color = fill!("#f80");
    assert_eq!(via_macro, Color::hex(0xff8800));
    assert_eq!(via_macro, Color::from("#f80"));
    assert_eq!(via_macro, Color::from("#FF8800"));

    // The four-digit form carries its alpha the same way.
    let translucent: Color = fill!("#f808");
    assert_eq!(translucent, Color::from("#FF880088"));
    assert_ne!(translucent.a, 1.0);
}

/// The paint-side grammars are values too: a theme or a fixture spells the same
/// literal a `view!` attribute does, and gets the same type back.
#[test]
fn the_paint_grammars_lower_to_their_values() {
    let flat: Color = fill!("#ff0000");
    let gradient: Gradient =
        fill!("linear-gradient(90deg, #ff0000, #0000ff)");
    // The paint grammar's run-time door, which did not exist before it moved: a theme file can now
    // spell a gradient, and it builds the gradient by hand's twin.
    {
        use riode::__primitives::primitives::Paint;
        use std::str::FromStr;
        let from_text = Paint::from_str("linear-gradient(90deg, #ff0000, #0000ff)").expect("a gradient");
        assert_eq!(from_text, Paint::Gradient(gradient.clone()));
        let listed = Paint::from_str("#101014, linear-gradient(90deg, #ff0000, #0000ff)")
            .expect("a material list");
        assert!(matches!(listed, Paint::List(materials) if materials.len() == 2));
    }
    let shadow: Shadow = shadow!("0pt 8pt 24pt #00000066");
    let stroke: (Measure, Color) = stroke!("1 #FFFFFF11");
    let outline: (Measure, Color, Measure) = outline!("2 #00000066");
    let transform: Transform = transform!("translate 0pt 4pt");
    let mask: Mask = mask!("box(24) minus band(45, 40)");
    let shape = shape!("squircle 12pt 2.4");

    // The unit survives the macro: a bare number on a stroke is a device pixel.
    assert_eq!(stroke.0, pixels(1.0));
    assert_eq!(outline.0, pixels(2.0));
    // The mask has a run-time twin now, and it reads the same grammar: `mask!` and
    // `primitives::mask::parse` build the same stage list.
    let from_text = riode::__primitives::primitives::parse_mask("box(24) minus band(45, 40)");
    assert_eq!(mask.stages().len(), from_text.stages().len());

    let _ = (flat, gradient, shadow, transform, shape);
}

/// The two readers of the colour words — this macro and `Color::from_str` — are
/// one vocabulary.
///
/// `Color::from_str` is the runtime door (a theme file, a database row) and the
/// macro is the build-time one; they were written separately, and the whole
/// class of bug this file exists for is the two drifting apart. Six words, both
/// readers, one answer.
#[test]
fn the_colour_words_agree_with_the_runtime_reader() {
    use std::str::FromStr;
    macro_rules! agree {
        ($($word:literal),+ $(,)?) => {$( {
            let attribute: Color = fill!($word);
            let runtime = Color::from_str($word).unwrap_or_else(|error| panic!("`{}`: {error}", $word));
            assert_eq!(attribute, runtime, "`{}` means one colour in both readers", $word);
        } )+};
    }
    agree!("transparent", "black", "white", "red", "green", "blue");

    // And case does not matter to either of them.
    let upper: Color = fill!("WHITE");
    assert_eq!(upper, Color::from_str("White").expect("the runtime reader folds case"));
}
