// Responsibility: Component-tag conditional lowering — axis arms against the component's AXES, exposed-attribute arms, and their `__when` form.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{ConditionalAttribute, NodeAttribute, NodeName};
use std::collections::HashMap;

use super::super::primitives::attr::attr_value;
use super::ast::{condition_expression, node_name_string, Element};

pub(crate) fn lower_component_conditionals(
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
                let value = attr_value(&key, attr);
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


/// The component tag's axis arms: the names no exposure backs, the seeded
/// reads against the component's `AXES`, and the const assertions that fail
/// the build naming an undeclared arm.
pub(crate) fn component_axis_arms(
    el: &Element,
    exposed: &HashMap<String, TokenStream2>,
    tag: &str,
) -> (Vec<String>, HashMap<String, TokenStream2>, Vec<TokenStream2>) {
    let mut names: Vec<String> = Vec::new();
    fn walk(
        cond: &ConditionalAttribute,
        exposed: &HashMap<String, TokenStream2>,
        names: &mut Vec<String>,
    ) {
        let mut push = |key: &NodeName| {
            let name = node_name_string(key);
            let Some(name) = name.strip_prefix('@').map(|n| n.to_string()) else {
                return;
            };
            if exposed.contains_key(&name) || names.contains(&name) {
                return;
            }
            names.push(name);
        };
        push(&cond.exposed_key);
        for (_, next) in &cond.additional {
            push(&next.exposed_key);
        }
        for attr in &cond.attributes {
            if let NodeAttribute::Conditional(nested) = attr {
                walk(nested, exposed, names);
            }
        }
    }
    for a in el.attributes() {
        if let NodeAttribute::Conditional(cond) = a {
            walk(cond, exposed, &mut names);
        }
    }
    let tag_ident = format_ident!("{}", tag);
    let mut cond_exposed = exposed.clone();
    let mut assertions = Vec::new();
    for name in &names {
        let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
        cond_exposed.insert(
            name.clone(),
            quote! {
                __caxes.has(::riode::dsl::axis::bit(
                    <#tag_ident as ::riode::dsl::HasAxes>::AXES,
                    #name_lit,
                ))
            },
        );
        assertions.push(quote! {
            const _: () = assert!(
                ::riode::dsl::axis::declares(
                    <#tag_ident as ::riode::dsl::HasAxes>::AXES,
                    #name_lit,
                ),
                ::std::concat!(
                    "view!: this component does not declare `@",
                    #name_lit,
                    "` — declare it with #[component(axes(...))]"
                )
            );
        });
    }
    (names, cond_exposed, assertions)
}
