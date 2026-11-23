// Responsibility: Concrete RSTML AST node types, token inspection, and element expression lowering.

use super::children::children_vec;
use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{Infallible, Node, NodeAttribute, NodeElement, NodeName};
use std::collections::HashMap;

pub type Element = NodeElement<Infallible>;
pub type ViewNode = Node<Infallible>;

pub struct EngineContext<'a> {
    pub el: &'a Element,
    pub flow: &'a FlowTables,
}

pub fn node_name_string(name: &NodeName) -> String {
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

pub fn element_expr(el: &Element, flow: &FlowTables) -> syn::Result<TokenStream2> {
    let tag = node_name_string(el.name());
    if tag.contains("::") {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: path-qualified component tags are not supported",
        ));
    }
    let cx = EngineContext { el, flow };

    if tag.chars().next().is_some_and(|c| c.is_lowercase()) {
        return super::generic::expand(cx);
    }

    let props = format_ident!("{}Props", tag);
    let mut chain = quote! { #props::builder() };
    let mut exposed = HashMap::new();
    for attr in el.attributes() {
        if let NodeAttribute::Attribute(attr) = attr {
            let key = node_name_string(&attr.key);
            if let Some(name) = key.strip_prefix('@') {
                if exposed
                    .insert(
                        name.to_owned(),
                        crate::primitives::attr::attr_value(name, attr),
                    )
                    .is_some()
                {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!("view!: exposed attribute `@{name}` is assigned more than once"),
                    ));
                }
            }
        }
    }
    for a in el.attributes() {
        match a {
            NodeAttribute::Conditional(conditional) => {
                for operation in lower_component_conditionals(
                    &[NodeAttribute::Conditional(conditional.clone())],
                    &exposed,
                    None,
                )? {
                    chain = quote! { #chain #operation };
                }
            }
            NodeAttribute::Attribute(attr) => {
                let key = node_name_string(&attr.key);
                if key.starts_with('@') {
                    continue;
                }
                if key == "children" {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: pass children as nested RSX, not `children=`",
                    ));
                }
                let method = format_ident!("{}", crate::primitives::attr::attr_method(&key));
                let val = crate::primitives::attr::attr_value(&key, attr);
                chain = quote! { #chain.#method(#val) };
            }
            NodeAttribute::Block(_) => {}
        }
    }
    if !el.children.is_empty() {
        let kids = children_vec(&el.children, flow)?;
        chain = quote! { #chain.children(#kids) };
    }
    Ok(quote! { #chain.build() })
}

fn lower_component_conditionals(
    attrs: &[NodeAttribute],
    exposed: &HashMap<String, TokenStream2>,
    parent: Option<TokenStream2>,
) -> syn::Result<Vec<TokenStream2>> {
    let mut out = Vec::new();
    for attr in attrs {
        match attr {
            NodeAttribute::Attribute(attr) => {
                let key = node_name_string(&attr.key);
                if key.starts_with('@') {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attributes cannot be declared inside a condition",
                    ));
                }
                let condition = parent.as_ref().ok_or_else(|| {
                    syn::Error::new_spanned(attr, "view!: missing component condition")
                })?;
                let method = format_ident!("__when_{}", key);
                let value = crate::primitives::attr::attr_value(&key, attr);
                out.push(quote! { .#method(move || #condition, #value) });
            }
            NodeAttribute::Conditional(conditional) => {
                let name = node_name_string(&conditional.exposed_key);
                let name = name.strip_prefix('@').ok_or_else(|| {
                    syn::Error::new_spanned(
                        &conditional.exposed_key,
                        "view!: conditions must test an exposed `@name` attribute",
                    )
                })?;
                let binding = exposed.get(name).ok_or_else(|| {
                    syn::Error::new_spanned(
                        &conditional.exposed_key,
                        format!("view!: condition uses `@{name}` without an exposed binding"),
                    )
                })?;
                let own = if let Some(expected) = &conditional.expected {
                    quote! {
                        ::riode::reactive::prop::IntoPropValue::into_prop_value(
                            (#binding).clone()
                        ).evaluate() == (#expected)
                    }
                } else {
                    quote! {
                        ::riode::reactive::prop::IntoPropValue::<bool>::into_prop_value(
                            (#binding).clone()
                        ).evaluate()
                    }
                };
                let condition = match &parent {
                    Some(parent) => quote! { (#parent) && (#own) },
                    None => own,
                };
                out.extend(lower_component_conditionals(
                    &conditional.attributes,
                    exposed,
                    Some(condition),
                )?);
            }
            NodeAttribute::Block(_) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "view!: computed attributes are not supported in component conditions",
                ));
            }
        }
    }
    Ok(out)
}
