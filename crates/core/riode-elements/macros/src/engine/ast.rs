// Responsibility: Concrete RSTML AST node types, token inspection, and element expression lowering.

use super::children::children_vec;
use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{
    ConditionalAttribute, ConditionalComparison, ConditionalJoin, Infallible, Node, NodeAttribute,
    NodeElement, NodeName,
};
use std::collections::HashMap;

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
    fn predicate(
        key: &NodeName,
        comparison: Option<&ConditionalComparison>,
        expected: Option<&syn::Expr>,
        exposed: &HashMap<String, TokenStream2>,
    ) -> syn::Result<TokenStream2> {
        let name = node_name_string(key);
        let name = name.strip_prefix('@').ok_or_else(|| {
            syn::Error::new_spanned(key, "view!: conditions must test an exposed `@name`")
        })?;
        let binding = exposed.get(name).ok_or_else(|| {
            syn::Error::new_spanned(
                key,
                format!("view!: condition uses `@{name}` without an exposed binding"),
            )
        })?;
        Ok(
            if let (Some(comparison), Some(expected)) = (comparison, expected) {
                quote! {
                    ::riode::reactive::prop::IntoPropValue::into_prop_value(
                        (#binding).clone()
                    ).evaluate() #comparison (#expected)
                }
            } else {
                quote! {
                    ::riode::reactive::prop::IntoPropValue::<bool>::into_prop_value(
                        (#binding).clone()
                    ).evaluate()
                }
            },
        )
    }

    let mut conjunction = predicate(
        &conditional.exposed_key,
        conditional.comparison.as_ref(),
        conditional.expected.as_ref(),
        exposed,
    )?;
    let mut disjunctions = Vec::new();
    for (join, next) in &conditional.additional {
        let next_expression = predicate(
            &next.exposed_key,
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

pub(crate) fn element_expr(el: &Element, flow: &FlowTables) -> syn::Result<TokenStream2> {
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
            NodeAttribute::Block(block) => {
                // `{..p}`: the builder value becomes the chain itself, so
                // later attributes chain on it — typed, and later wins.
                let props = crate::engine::spread::spread_expr(block, "component")?;
                chain = quote! { #props };
            }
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
                let own = condition_expression(conditional, exposed)?;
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
