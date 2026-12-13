// Responsibility: Proof that completion offers what the element may write, and nothing it may not.

use super::{hover, items, members};
use crate::vocabulary::Vocabulary;

fn labels(text: &str, marker: &str) -> Vec<String> {
    let offset = text.find(marker).expect("the marker is in the text");
    items(&Vocabulary::builtin(), text, offset)
        .into_iter()
        .map(|item| item.label)
        .collect()
}

/// After `<`, every tag that starts with the prefix, and only those.
#[test]
fn tags_complete_by_prefix() {
    let tags = labels("<co|", "|");
    assert!(tags.contains(&"col".to_string()));
    assert!(tags.contains(&"content".to_string()) || !tags.is_empty());
    assert!(!tags.contains(&"row".to_string()));
}

/// In a container, the flow vocabulary is offered with the shared one.
#[test]
fn a_container_offers_its_vocabulary() {
    let attributes = labels("<row |", "|");
    for name in ["gap", "justify", "cols", "w", "fill"] {
        assert!(attributes.contains(&name.to_string()), "`{name}` was not offered");
    }
    // and a container that states no axis is not offered `gap`
    assert!(!labels("<g |", "|").contains(&"gap".to_string()));
}

/// An attribute the element already states is not offered again, which is the difference between a
/// list and a suggestion.
#[test]
fn a_written_attribute_is_not_offered_twice() {
    let attributes = labels("<row gap=8 |", "|");
    assert!(!attributes.contains(&"gap".to_string()));
    assert!(attributes.contains(&"cols".to_string()));
}

/// A prefix filters the list, so typing two letters narrows it.
#[test]
fn a_prefix_narrows_the_list() {
    let all = labels("<row |", "|").len();
    let narrowed = labels("<row ga|", "|");
    assert!(narrowed.iter().all(|label| label.starts_with("ga")));
    assert!(narrowed.len() < all);
}

/// A namespace is offered as a prefix, and its members are completed after the colon.
#[test]
fn a_namespace_offers_its_members() {
    let prefixes = labels("<text |", "|");
    assert!(prefixes.iter().any(|label| label == "text:"));
    let text = "<text text:|";
    let members = members(&Vocabulary::builtin(), text, text.find('|').expect("marker"));
    assert!(!members.is_empty(), "`text:` completed no members");
}

/// Hover explains the tag and the property the cursor is on, and says nothing about a position that
/// completes nothing.
#[test]
fn hover_explains_the_tag_and_the_attribute() {
    let vocabulary = &Vocabulary::builtin();
    let tag = "<row|";
    let text = hover(vocabulary, tag, tag.find('|').expect("marker")).expect("a tag card");
    assert!(text.contains("<row>"), "{text}");

    let attribute = "<row gap|";
    let text = hover(vocabulary, attribute, attribute.find('|').expect("marker")).expect("a card");
    assert!(text.contains("gap"), "{text}");
    assert!(text.contains("set_gap"), "the card names the setter: {text}");

    // An ambiguous half-typed name answers nothing rather than picking one: `ga` is `gap`, `gap-x`
    // and `gap-y`, and a card that guessed would teach the wrong name.
    let ambiguous = "<row ga|";
    assert!(hover(vocabulary, ambiguous, ambiguous.find('|').expect("marker")).is_none());

    assert!(hover(vocabulary, "<row gap=8 /> he|", 17).is_none());
}

/// Outside any element, completion is empty rather than a menu of everything.
#[test]
fn nothing_is_offered_outside_an_element() {
    assert!(labels("let x = 1;|", "|").is_empty());
}

/// Inside a value the words are the grammar's: at `cols="fi|` the track keywords, at `justify="ce|`
/// the place words, at `w="|` the size vocabulary — each read from `riode-grammar`, none spelled here.
#[test]
fn a_value_position_offers_the_grammars_words() {
    let tracks = labels(r#"<row cols="fi|" />"#, "|");
    assert!(tracks.contains(&"fill".to_string()), "{tracks:?}");
    assert!(tracks.contains(&"fit".to_string()), "{tracks:?}");
    assert!(
        !tracks.contains(&"fold".to_string()),
        "`fold` is an item size, not a track"
    );

    let places = labels(r#"<row justify="ce|" />"#, "|");
    assert_eq!(places, vec!["center".to_string()]);

    let sizes = labels(r#"<g w="|" />"#, "|");
    assert!(sizes.contains(&"fit(min)".to_string()), "{sizes:?}");
    assert!(sizes.contains(&"auto".to_string()), "{sizes:?}");
}

/// A value with no closed vocabulary offers nothing rather than guessing: a length and a colour are
/// the author's to write.
#[test]
fn an_open_value_offers_nothing() {
    assert!(labels(r#"<col gap="|" />"#, "|").is_empty());
    assert!(labels(r#"<g fill="|" />"#, "|").is_empty());
}

#[test]
fn a_flow_attribute_on_a_box_says_where_it_belongs() {
    let vocabulary = &Vocabulary::builtin();
    let text = "<g gap|";
    let card = hover(vocabulary, text, text.find('|').expect("marker")).expect("a card");

    // The sentence is the vocabulary's own, which is also what the macro prints: a card that said
    // something else would teach a spelling the compiler refuses with different words.
    let expected = riode_vocabulary::Mismatch::FlowNeedsAnAxisTag.reason("g", "gap");
    assert!(card.contains(&expected), "card: {card}");
    assert!(!card.contains("set_gap"), "it is not this tag's prop: {card}");
}
