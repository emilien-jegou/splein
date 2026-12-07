// Responsibility: Tests for `Color`'s printable spelling — the grammar's own, and a byte-exact round
// trip through it.

use super::Color;
use std::str::FromStr;

/// The printed form is the string the grammar parses, so a colour survives a trip through text — the
/// question a theme file, a panel and a grammar hole all ask.
#[test]
fn a_colour_prints_as_the_grammar_spells_it() {
    let opaque = Color::hex(0x101014);
    assert_eq!(opaque.to_string(), "#101014", "six digits when it is opaque");

    let translucent = Color::hex_alpha(0x101014, 0.5);
    assert_eq!(
        translucent.to_string().len(),
        9,
        "eight digits and the hash when alpha is not 1: {translucent}"
    );
    assert!(
        translucent.to_string().starts_with("#101014"),
        "and the rgb part is unchanged: {translucent}"
    );
}

/// `from_str` of `to_string` is the colour it started from, to the byte the grammar carries.
#[test]
fn the_print_round_trips_through_the_parser() {
    for hex in [0x000000, 0x101014, 0xFFFFFF, 0xFF8800, 0x7F3F1F] {
        let colour = Color::hex(hex);
        let read = Color::from_str(&colour.to_string()).expect("its own spelling parses");
        assert_eq!(
            read.to_string(),
            colour.to_string(),
            "a colour survives its own print: {colour} -> {read}"
        );
    }
    let half = Color::hex_alpha(0x22CC88, 0.25);
    assert_eq!(
        Color::from_str(&half.to_string()).expect("its own spelling parses").to_string(),
        half.to_string()
    );
}
