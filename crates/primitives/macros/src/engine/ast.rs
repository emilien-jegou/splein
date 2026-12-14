// Responsibility: Concrete RSTML AST node types and element expression lowering.

use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_rsx::node::{
    ConditionalAttribute, ConditionalComparison, ConditionalJoin, Infallible, Node, NodeElement,
    NodeName,
};
use std::collections::HashMap;
use syn::spanned::Spanned;

pub(crate) type Element = NodeElement<Infallible>;
pub(crate) type ViewNode = Node<Infallible>;

pub(crate) struct EngineContext<'a> {
    pub el: &'a Element,
    pub flow: &'a FlowTables,
}

pub(crate) fn node_name_string(name: &NodeName) -> String {
    match name {
        NodeName::Path(p) => p
            .path
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect::<Vec<_>>()
            .join("::"),
        other => other.to_string().trim().to_string(),
    }
}

pub(crate) fn condition_expression(
    conditional: &ConditionalAttribute,
    exposed: &HashMap<String, TokenStream2>,
) -> syn::Result<TokenStream2> {
    #[allow(clippy::too_many_arguments)] // One condition grammar, read at once: the arm's shape has this many parts.
    fn predicate(
        negated: Option<&syn::Token![!]>,
        key: &NodeName,
        access: &[syn::Ident],
        comparison: Option<&ConditionalComparison>,
        expected: Option<&syn::Expr>,
        exposed: &HashMap<String, TokenStream2>,
    ) -> syn::Result<TokenStream2> {
        let name = node_name_string(key);
        let name = super::generic::exposed_name(&name).ok_or_else(|| {
            syn::Error::new_spanned(key, "view!: conditions must test an exposed `@name`")
        })?;
        // The binding is the tag's *typed* read of that declaration — an `Axis<T>` — so a bare
        // `if @name` asks the flag and a comparison asks the value, and the type of the comparison
        // comes from the declaration rather than from the literal on the right.
        let binding = exposed.get(&name).ok_or_else(|| {
            syn::Error::new_spanned(
                key,
                format!("view!: condition uses `@{name}` without an exposed binding"),
            )
        })?;
        // A field path reads the value (`@item.kind`), so it needs `get` even with no comparison;
        // a bare `@flag` is the flag itself.
        let read = if access.is_empty() && comparison.is_none() {
            quote! { (#binding).is_set() }
        } else {
            let fields = access.iter();
            quote! { (#binding).get() #(.#fields)* }
        };
        let test = match (comparison, expected) {
            (Some(comparison), Some(expected)) => quote! { #read #comparison (#expected) },
            _ => read,
        };
        Ok(match negated {
            Some(not) => quote! { #not(#test) },
            None => test,
        })
    }

    let mut conjunction = predicate(
        conditional.negated.as_ref(),
        &conditional.exposed_key,
        &conditional.access,
        conditional.comparison.as_ref(),
        conditional.expected.as_ref(),
        exposed,
    )?;
    let mut disjunctions = Vec::new();
    for (join, next) in &conditional.additional {
        let next_expression = predicate(
            next.negated.as_ref(),
            &next.exposed_key,
            &next.access,
            next.comparison.as_ref(),
            next.expected.as_ref(),
            exposed,
        )?;
        match join {
            ConditionalJoin::And(_) => {
                conjunction = quote! { (#conjunction) && (#next_expression) };
            }
            ConditionalJoin::Or(_) => {
                disjunctions.push(conjunction);
                conjunction = next_expression;
            }
        }
    }
    disjunctions.push(conjunction);
    Ok(disjunctions
        .into_iter()
        .reduce(|left, right| quote! { (#left) || (#right) })
        .expect("conditional expression always has its first predicate"))
}

/// The key a component's attribute dispatch matches on: `gap`, or `on : click`.
///
/// A namespaced attribute keeps its two halves as separate tokens — the component's `*_attr!` has one
/// arm per namespace it serves, and the member is a token the record's own dispatcher matches. The
/// member is normalized here (`on:pointer-down` becomes `on : pointer_down`) because the record's arms
/// are its Rust field names, and this is the one place a call site's spelling becomes one.
pub(crate) fn attribute_key(
    key: &str,
    attr: &riode_rsx::node::KeyedAttribute,
) -> syn::Result<TokenStream2> {
    let span = attr.key.span();
    let Some((namespace, member)) = riode_grammar::namespace::split(key) else {
        // `ref` is a Rust keyword, so it cannot be an identifier — and it is the spelling the ref
        // page teaches. It names the setter it always named, on every tag, instead of being the one
        // attribute a component tag refuses for a reason no author can act on.
        if key == "ref" {
            return Ok(quote! { bind_ref });
        }
        // The plain branch takes the attribute spelling too: `tab-index=` names `tab_index`, and
        // the identifier is the Rust word, not the kebab one.
        return ident_at(&key.replace('-', "_"), span);
    };
    let namespace = ident_at(namespace, span)?;
    let member = ident_at(&riode_grammar::namespace::normalize(member), span)?;
    Ok(quote! { #namespace : #member })
}

/// One word of an attribute key as an identifier, or the refusal that says why it is not one.
fn ident_at(word: &str, span: proc_macro2::Span) -> syn::Result<TokenStream2> {
    syn::parse_str::<syn::Ident>(word)
        .map(|ident| quote! { #ident })
        .map_err(|_| {
            syn::Error::new(
                span,
                format!(
                    "view!: `{word}` is not a Rust name, so no attribute can be spelled with it"
                ),
            )
        })
}

/// The control-flow tags this DSL no longer has, with the Rust form that replaced each.
///
/// They were extractors that ran before the parser, so `<if>` never reached here and had no reason to
/// be named. It reaches here now, and `if` is a keyword: without this table the author would be told
/// that a component type `if` does not exist, which is a true sentence about the wrong problem.
fn retired_flow_tag(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "if" | "else" => "`if cond { … }` / `else { … }` between children",
        "for" => "`for item in items key={…} { … }`",
        "match" | "case" => "`match scrutinee { PAT => { … } }`",
        _ => return None,
    })
}

fn is_lowercase(tag: &str) -> bool {
    tag.chars().next().is_some_and(|c| c.is_lowercase())
}

/// One tag as a Rust name: kebab is snake, the way an attribute name is normalized, and a spelling no
/// identifier can carry is refused here rather than becoming a `format_ident!` panic.
pub(crate) fn element_expr(el: &Element, flow: &FlowTables) -> syn::Result<TokenStream2> {
    let tag = node_name_string(el.name());
    if let Some(bare) = retired_flow_tag(&tag) {
        return Err(syn::Error::new_spanned(
            el.name(),
            format!("view!: `<{tag}>` is not a tag — control flow is written as {bare}"),
        ));
    }
    if tag.contains("::") {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: path-qualified component tags are not supported",
        ));
    }
    let cx = EngineContext { el, flow };

    // The tag table decides for every tag the elements ship: a row that is not a component lowers as
    // an element, and the row names the item. A tag the table does not name is the caller's, and the
    // only thing a proc macro can read about it is its spelling — a lowercase tag is an element module
    // in scope (`hello::build()` and one setter per attribute), a CamelCase one is a component record.
    // That is a *convention*, stated here once; what a tag *is* is the table's answer, and this is
    // only where a tag the table knows nothing about gets read.
    if riode_vocabulary::tags::element_tag(&tag) || is_lowercase(&tag) {
        return super::generic::expand(cx);
    }

    component_expr(el, flow, &tag)
}

fn component_expr(el: &Element, flow: &FlowTables, tag: &str) -> syn::Result<TokenStream2> {
    super::component_expr::lower(el, flow, tag)
}
