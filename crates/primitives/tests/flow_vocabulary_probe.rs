// Responsibility: The `items=` / `justify=` / `content=` vocabularies, checked against each other —
// the attribute path the compiler checks and the `FromStr` path a Rust caller reaches must accept the
// same words.

//! This is the fixture `roadmap/grammars.md` asks for, for the three flow properties whose word
//! lists used to be two: `items` (eleven aliases in the attribute, four in the parser) and
//! `justify` / `content` (ten in the attribute, four in the parser). The attribute macros are the
//! authority while compiling, so the assertion is *agreement*: for every word, both paths produce
//! the same value.
//!
//! Adding a word to one list and not the other fails here, which is the point — the two lists are
//! still two pieces of source, and this is what keeps them one vocabulary.
//!
//! The lists are written as macro arguments rather than as a `const &[&str]` because a prop macro
//! takes a literal: the word has to be in the token stream, not in a variable.

use riode_core::foundation::{Alignment, Distribution};

/// Runs one word through both paths and asserts they agree.
macro_rules! agree {
    ($module:ident, $type:ty, $($word:literal => $expected:expr),+ $(,)?) => {
        $(
            assert_eq!(
                riode_primitives::group::syntax::$module::__prop!($word),
                $expected,
                "attribute path: `{}`",
                $word
            );
            assert_eq!(
                <$type>::from($word),
                $expected,
                "Rust path: `{}`",
                $word
            );
        )+
    };
}

/// `items=` — the four alignments and the axis words that name them.
#[test]
fn the_items_attribute_and_from_str_agree() {
    agree!(
        items,
        Alignment,
        "start" => Alignment::Start,
        "left" => Alignment::Start,
        "top" => Alignment::Start,
        "before" => Alignment::Start,
        "center" => Alignment::Center,
        "middle" => Alignment::Center,
        "end" => Alignment::End,
        "right" => Alignment::End,
        "bottom" => Alignment::End,
        "after" => Alignment::End,
        "stretch" => Alignment::Stretch,
    );
}

/// `justify=` — the distribution vocabulary.
#[test]
fn the_justify_attribute_and_from_str_agree() {
    agree!(
        justify,
        Distribution,
        "start" => Distribution::Start,
        "left" => Distribution::Start,
        "center" => Distribution::Center,
        "end" => Distribution::End,
        "between" => Distribution::SpaceBetween,
        "space-between" => Distribution::SpaceBetween,
        "around" => Distribution::Around,
        "space-around" => Distribution::Around,
        "evenly" => Distribution::Evenly,
        "space-evenly" => Distribution::Evenly,
    );
}

/// `content=` is the same distribution vocabulary on the wrapped line bands, so it accepts exactly
/// what `justify=` accepts.
#[test]
fn the_content_attribute_is_the_distribution_vocabulary() {
    agree!(
        content,
        Distribution,
        "start" => Distribution::Start,
        "between" => Distribution::SpaceBetween,
        "around" => Distribution::Around,
        "evenly" => Distribution::Evenly,
    );
}
