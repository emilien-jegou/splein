// Responsibility: Proof that a property's word list is the grammar's own, and empty where it has none.

use super::words;

/// A closed vocabulary comes from the grammar crate, so a word the parser refuses is never offered.
#[test]
fn a_closed_vocabulary_is_the_grammars() {
    assert_eq!(words("justify"), riode_grammar::place::DISTRIBUTIONS.to_vec());
    assert_eq!(words("items"), riode_grammar::place::ALIGNMENTS.to_vec());
    assert_eq!(words("cols"), riode_grammar::track::KEYWORDS.to_vec());
    assert_eq!(words("w"), riode_grammar::sizing::KEYWORDS.to_vec());
    // `fold` is a size and not a track: the two readings share most words and not all of them.
    assert!(words("w").contains(&"fold"));
    assert!(!words("cols").contains(&"fold"));
}

/// A property whose value is a length, a colour or an expression has no words to offer, and an unknown
/// name is the same answer rather than a guess.
#[test]
fn an_open_vocabulary_offers_nothing() {
    for name in ["gap", "p", "fill", "w2", "aria-label"] {
        assert!(words(name).is_empty(), "`{name}` offered words");
    }
}

/// An attribute is kebab and a row is a Rust name; the lookup takes either.
#[test]
fn both_spellings_ask_the_same_question() {
    assert_eq!(words("self-align"), words("self_align"));
    assert_eq!(words("auto-rows"), words("auto_rows"));
}
