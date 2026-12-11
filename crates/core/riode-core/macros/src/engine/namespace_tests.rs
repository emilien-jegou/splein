// Responsibility: Pins the namespace arms a component's dispatch carries — one per `#[prop(expand)]`
// argument, and the refusal that names the namespaces it serves.

use super::{arms, bundle_attrs_ident, Served};

fn listener(renamed: bool) -> Served {
    Served {
        namespace: "on".to_string(),
        renamed,
        ty: syn::parse_str("Listener").expect("a type"),
    }
}

fn generated(served: &[Served]) -> String {
    let name = syn::Ident::new("Chip", proc_macro2::Span::call_site());
    arms(&name, served).to_string()
}

/// The call site's namespace reaches the record, resolved there: the member token is forwarded and
/// the record decides whether it owns it.
#[test]
fn a_served_namespace_forwards_its_member() {
    let tokens = generated(&[listener(false)]);

    assert!(tokens.contains("on : $ member : ident"), "{tokens}");
    assert!(tokens.contains("Listener_attrs !"), "{tokens}");
    assert!(tokens.contains("__bundle"), "{tokens}");
}

/// A renamed namespace forwards the member with no namespace left: the component resolved it, which
/// is what `#[prop(expand, ns = "onv2")]` means.
#[test]
fn a_renamed_namespace_forwards_a_resolved_member() {
    let tokens = generated(&[listener(true)]);

    assert!(tokens.contains("(on : $ member"), "{tokens}");
    assert!(tokens.contains("Listener_attrs ! (: $ member"), "{tokens}");
}

/// A namespace the component does not serve is refused by name, listing what it does serve.
#[test]
fn an_unserved_namespace_is_refused_with_the_served_list() {
    let tokens = generated(&[listener(false)]);

    assert!(tokens.contains("compile_error"), "{tokens}");
    assert!(tokens.contains("it serves"), "{tokens}");
    assert!(tokens.contains("`on`"), "{tokens}");
}

/// A component with no namespace refuses every namespaced attribute with its own message, not the
/// parser's "no rules expected the token `:`".
#[test]
fn a_component_without_namespaces_says_so() {
    let tokens = generated(&[]);

    assert!(tokens.contains("takes no namespaced attributes"), "{tokens}");
}

/// The record's dispatcher macro is named for its type, which is what the arm calls.
#[test]
fn the_dispatch_macro_is_named_for_the_record() {
    let ty = syn::parse_str::<syn::Type>("props::Listener").expect("a type");

    assert_eq!(bundle_attrs_ident(&ty).to_string(), "Listener_attrs");
}
