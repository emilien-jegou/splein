// Responsibility: The colour grammar's tests — every name, every hex width, and the spellings it
// must refuse rather than guess at.

use super::{parse, Hex, Named, Spec};

fn hex(value: u32, has_alpha: bool) -> Hex {
    Hex { value, has_alpha }
}

#[test]
fn the_six_names() {
    for (word, expected) in [
        ("transparent", Named::Transparent),
        ("black", Named::Black),
        ("white", Named::White),
        ("red", Named::Red),
        ("green", Named::Green),
        ("blue", Named::Blue),
    ] {
        assert_eq!(parse(word), Ok(Spec::Named(expected)), "`{word}`");
        // Case never matters, because a stylesheet-trained author writes `White`.
        assert_eq!(parse(&word.to_uppercase()), Ok(Spec::Named(expected)), "`{word}` folded");
    }
}

#[test]
fn every_hex_width() {
    assert_eq!(parse("#f80"), Ok(Spec::Hex(hex(0xff8800, false))), "three digits double");
    assert_eq!(
        parse("#f808"),
        Ok(Spec::Hex(hex(0xff880088, true))),
        "four digits double, alpha included"
    );
    assert_eq!(parse("#ff8800"), Ok(Spec::Hex(hex(0xff8800, false))));
    assert_eq!(parse("#ff880088"), Ok(Spec::Hex(hex(0xff880088, true))));
    assert_eq!(
        parse("  #FF8800  "),
        Ok(Spec::Hex(hex(0xff8800, false))),
        "surrounding space is fine"
    );
}

#[test]
fn the_channels_read_either_width() {
    assert_eq!(hex(0xff8800, false).channels().0, 0xff);
    let (_, _, _, alpha) = hex(0xff8800, false).channels();
    assert_eq!(alpha, 0xff, "a colour with no alpha is opaque");
    let (_, _, _, alpha) = hex(0xff880080, true).channels();
    assert_eq!(alpha, 0x80);
}

/// A bad colour names the spelling it wanted: the words when the input looks like a word, the hex
/// widths when it looks like hex. A refusal that says only "invalid" is the failure mode this crate
/// exists to remove.
#[test]
fn a_bad_colour_names_what_it_wanted() {
    for input in ["", "grey"] {
        let error = parse(input).expect_err(input);
        assert!(
            error.message().contains("`white`"),
            "the words are listed for `{input}`: {error}"
        );
    }
    // `#ff88` is the four-digit form (alpha included), not a mistake — the two-digit spelling is
    // the one that has no colour.
    for input in ["#ff", "#gg8800"] {
        let error = parse(input).expect_err(input);
        assert!(
            error.message().contains("`#rrggbbaa`"),
            "the hex widths are listed for `{input}`: {error}"
        );
    }
}
