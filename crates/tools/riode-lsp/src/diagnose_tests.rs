// Responsibility: Proof of the three spellings the vocabulary refuses, and of the code it must leave alone.

use super::*;
use crate::vocabulary::Vocabulary;

/// The messages `diagnose` reports for one document, in order.
fn messages(text: &str) -> Vec<String> {
    diagnose(text, &Vocabulary::builtin())
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn an_unknown_element_is_reported_with_a_suggestion() {
    let found = messages("view! {\n    <roww gap=8 />\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("<roww>") && found[0].contains("row"),
        "the message must name the spelling and the nearest element: {}",
        found[0]
    );
}

#[test]
fn an_attribute_a_tag_does_not_have_is_reported() {
    let found = messages("view! { <g gap=8 /> }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0],
        riode_vocabulary::Mismatch::FlowNeedsAnAxisTag.reason("g", "gap"),
        "the diagnostic is the macro's sentence, not a second opinion about the same mistake"
    );
    // The same attribute on an axis-bearing tag is what it is for.
    assert!(messages("view! { <row gap=8 /> }").is_empty());
}

#[test]
fn a_misspelt_attribute_suggests_the_one_meant() {
    let found = messages("view! { <g fil=8 /> }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`fill`"), "expected `fill` in: {}", found[0]);
}

#[test]
fn the_same_attribute_twice_is_reported_once() {
    let found = messages("view! { <g w=8 w=9 /> }");
    assert_eq!(found.len(), 1, "only the second `w` is news: {found:?}");
    assert!(found[0].contains("written twice"), "{}", found[0]);
}

#[test]
fn a_namespaced_attribute_is_read_from_its_namespace() {
    assert!(messages("view! { <text text:fs=14 text:fw=600 /> }").is_empty());
    let found = messages("view! { <text text:nope=1 /> }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("text:nope"), "{}", found[0]);
}

#[test]
fn values_are_skipped_not_read() {
    // Every one of these holds something that looks like a tag or an attribute inside a value, or a
    // comparison that is not markup. None of it is a spelling the author wrote.
    let text = r#"view! {
    <g w={if a < b { 10.0 } else { 20.0 }} fill="a < b" left=widths[0] />
    <text>"x < y and z"</text>
}"#;
    assert!(messages(text).is_empty(), "{:?}", messages(text));
}

#[test]
fn rust_outside_a_view_body_is_not_judged() {
    // `Vec<T>` and a comparison are not elements, and a file with no `view!` in it has no DSL to check.
    let text = "fn f(items: Vec<String>) -> bool { items.len() < 3 }\nstruct Wrap<T> { inner: T }\n";
    assert!(messages(text).is_empty(), "{:?}", messages(text));
}

#[test]
fn two_view_bodies_are_both_read() {
    let text = "view! { <roww /> }\nfn other() { view! { <coll /> } }";
    let found = messages(text);
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_clean_document_reports_nothing() {
    let text = r##"view! {
    <col gap=12 w="fill">
        <row items="center" gap=8>
            <g w=120 h=40 fill="#FF0000" rounded=8 />
            <text fs=14 color="#9CA3AF">"label"</text>
        </row>
        <scroll axis="y" h="fill">
            <col gap=4>{rows}</col>
        </scroll>
    </col>
}"##;
    assert!(messages(text).is_empty(), "{:?}", messages(text));
}

#[test]
fn a_range_covers_the_spelling_it_is_about() {
    // The underline is the word, not the line: an editor that highlights the whole line for one bad
    // attribute is unreadable on a long element.
    let text = "view! { <g fil=8 /> }";
    let found = diagnose(text, &Vocabulary::builtin());
    assert_eq!(found.len(), 1);
    assert_eq!(&text[found[0].start..found[0].end], "fil");
}
