// Responsibility: Pins the arms a namespaced record's dispatcher carries — the two doors, and the
// refusal that names the namespace it does serve.

use super::{arms, namespace_ident};

/// The record is named `Listener`; the tests read the generated tokens as text.
fn generated(namespace: Option<&str>) -> String {
    let name = syn::Ident::new("Listener", proc_macro2::Span::call_site());
    arms(&name, namespace).expect("a namespace is an identifier").to_string()
}

/// Both doors delegate to the member arms: one that a call site wrote (`on : click`), one that a
/// component already resolved (`: click`). The delegation is the whole point — the member list is
/// stated once, by the fields.
#[test]
fn a_named_record_answers_its_namespace_and_delegates() {
    let tokens = generated(Some("on"));

    assert!(tokens.contains("on : $ member : ident"), "{tokens}");
    assert!(tokens.contains("(: $ member : ident"), "{tokens}");
    assert_eq!(
        tokens.matches("Listener_attrs !").count(),
        2,
        "one delegation per door: {tokens}"
    );
}

/// A namespace the record does not serve is refused with the one it does — the error is where the
/// information is.
#[test]
fn another_namespace_is_refused_with_the_one_served() {
    let tokens = generated(Some("on"));

    assert!(tokens.contains("compile_error"), "{tokens}");
    assert!(tokens.contains("it serves"), "{tokens}");
    assert!(tokens.contains("\"on\""), "{tokens}");
}

/// A record that declares no namespace still says so, instead of the parser's "no rules expected the
/// token `:`".
#[test]
fn a_record_without_a_namespace_says_so() {
    let tokens = generated(None);

    assert!(tokens.contains("declares none"), "{tokens}");
    assert!(tokens.contains("default_namespace"), "{tokens}");
    assert!(!tokens.contains("Listener_attrs !"), "{tokens}");
}

/// A namespace is written before a colon, so it is one identifier and nothing else.
#[test]
fn a_namespace_that_is_not_a_word_is_refused() {
    namespace_ident("on").expect("a word");

    let error = namespace_ident("on-two").expect_err("a hyphen is not an identifier");
    assert!(error.to_string().contains("not an identifier"), "{error}");
}

/// The arms name the member arms of the record, not a list of members of their own.
#[test]
fn no_member_list_is_repeated_here() {
    let tokens = generated(Some("on"));

    assert!(!tokens.contains("click"), "the members are the fields': {tokens}");
}
