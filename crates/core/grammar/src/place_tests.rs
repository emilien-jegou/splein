// Responsibility: The place grammar's tests — the one-value and two-value forms, the two word
// tables, and the fallback a cross-only word gets on the main axis.

use super::{alignment, distribution, parse, Alignment, Distribution, Spec};

#[test]
fn one_value_sets_both_axes() {
    assert_eq!(
        parse("center").expect("both axes"),
        Spec {
            items: Alignment::Center,
            justify: Distribution::Center
        }
    );
    assert_eq!(
        parse("start").expect("both axes"),
        Spec {
            items: Alignment::Start,
            justify: Distribution::Start
        }
    );
}

/// A cross-only word has no main-axis meaning, and `Start` is what leaves that axis alone.
#[test]
fn a_cross_only_word_falls_back_to_start_on_the_main_axis() {
    assert_eq!(
        parse("stretch").expect("cross only"),
        Spec {
            items: Alignment::Stretch,
            justify: Distribution::Start
        }
    );
}

#[test]
fn two_values_are_cross_then_main() {
    assert_eq!(
        parse("end between").expect("a pair"),
        Spec {
            items: Alignment::End,
            justify: Distribution::SpaceBetween
        }
    );
    assert_eq!(
        parse("center space-evenly").expect("a pair"),
        Spec {
            items: Alignment::Center,
            justify: Distribution::Evenly
        }
    );
}

/// The physical words resolve to the logical edges: a stylesheet written for a row and one written
/// for a column both read the same vocabulary.
#[test]
fn physical_words_name_the_logical_edges() {
    assert_eq!(alignment("left"), Some(Alignment::Start));
    assert_eq!(alignment("top"), Some(Alignment::Start));
    assert_eq!(alignment("bottom"), Some(Alignment::End));
    assert_eq!(alignment("after"), Some(Alignment::End));
    assert_eq!(distribution("space-around"), Some(Distribution::Around));
    // Any case and either separator, like every keyword in the kit.
    assert_eq!(alignment("SPACE_BETWEEN"), None, "that is a main-axis word");
    assert_eq!(distribution("Space_Between"), Some(Distribution::SpaceBetween));
}

#[test]
fn a_refusal_names_the_axis_and_the_words() {
    let error = parse("between").expect_err("not a cross value");
    assert!(error.message().contains("cross-axis"), "{error}");
    let error = parse("stretch stretch").expect_err("not a main value");
    assert!(error.message().contains("main-axis"), "{error}");
    let error = parse("center center center").expect_err("too many");
    assert!(error.message().contains("one value or two"), "{error}");
    assert!(parse("").is_err());
}

/// Every word the tables declare is a word the parser accepts — the property that makes them
/// completable: an editor offering a word the grammar refuses is worse than offering nothing.
#[test]
fn every_declared_word_parses() {
    for word in super::ALIGNMENTS {
        assert!(
            super::alignment(word).is_some(),
            "`{word}` is declared and refused"
        );
    }
    for word in super::DISTRIBUTIONS {
        assert!(
            super::distribution(word).is_some(),
            "`{word}` is declared and refused"
        );
    }
    // A cross word alone is a placement, which is why the two tables are one grammar.
    for word in super::ALIGNMENTS {
        assert!(super::parse(word).is_ok(), "`place=\"{word}\"` is refused");
    }
    // And so is a distribution as the second value.
    for word in super::DISTRIBUTIONS {
        let value = format!("start {word}");
        assert!(super::parse(&value).is_ok(), "`place=\"{value}\"` is refused");
    }
}
