// Responsibility: Uses the kit the way a prop outside this repository would — one declaration, then
// both doors, asserting they cannot disagree.

//! A grammar declared here is a *third party's*: nothing in the table names a framework type, which
//! is the whole point. The assertions are therefore parity assertions — the build-time door and the
//! run-time twin must answer identically for every word, and a word nobody declared must fail the
//! same way in both.

use riode_grammar_macros::riode_grammar;

/// A value type that belongs to the declaring crate, not to the framework.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accent {
    Coral,
    Teal,
}

mod shade {
    /// A second value type, reached by a path, so the declaration's `: Type` is exercised as a
    /// qualified name and not just a bare ident.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Shade {
        Light,
        Dark,
    }
}

riode_grammar! {
    /// The accent words a card accepts, in the spellings an author may use.
    pub accent: Accent {
        "coral" => Accent::Coral,
        "teal" => Accent::Teal,
        // Two spellings of one word: `normalize` reads `_` as `-`, so the table lists both and the
        // emitted `match` keeps one arm.
        "tea_green" => Accent::Teal,
        "tea-green" => Accent::Teal,
    }
}

riode_grammar! {
    /// The surface shade, by path.
    pub shade: shade::Shade {
        "light" => shade::Shade::Light,
        "dark" => shade::Shade::Dark,
    }
}

#[test]
fn a_declared_word_builds_its_value_while_compiling() {
    assert_eq!(accent!("coral"), Accent::Coral);
    assert_eq!(accent!("teal"), Accent::Teal);
    assert_eq!(shade!("dark"), shade::Shade::Dark);
}

#[test]
fn both_doors_answer_identically() {
    assert_eq!(parse_accent("coral"), Ok(accent!("coral")));
    assert_eq!(parse_accent("teal"), Ok(accent!("teal")));
    assert_eq!(parse_shade("light"), Ok(shade!("light")));
}

#[test]
fn the_two_spellings_of_one_word_are_one_word() {
    assert_eq!(accent!("tea_green"), Accent::Teal);
    assert_eq!(accent!("tea-green"), Accent::Teal);
    assert_eq!(parse_accent("TEA_GREEN"), Ok(Accent::Teal));
}

#[test]
fn a_word_nobody_declared_names_the_words_that_exist() {
    let error = parse_accent("tangerine").expect_err("`tangerine` is not a word");
    assert_eq!(error.message(), "`accent` has no word `tangerine` — expected one of: `coral`, `teal`, `tea-green`");
}

/// The emitted twin is the `&str` door the prop's own reader calls, so it reads a word the same way
/// a literal does: case and `_` do not matter, an undeclared word does.
#[test]
fn the_run_time_door_is_as_lenient_as_the_literal() {
    assert_eq!(parse_accent("  CORAL  "), Ok(Accent::Coral));
    assert_eq!(parse_shade("Dark"), Ok(shade::Shade::Dark));
    assert!(parse_shade("medium").is_err());
}
