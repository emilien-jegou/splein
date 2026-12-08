// Responsibility: Component-tag conditional lowering — axis arms against the component's AXES, exposed-attribute arms, and the T5.9 `PropsWhen` bag.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{ConditionalAttribute, NodeAttribute, NodeName};
use std::collections::HashMap;

use super::super::primitives::attr::attr_value;
use super::ast::{condition_expression, node_name_string, Element};

/// Lowers one call-site `if @axis { … }` arm on a component tag into a
/// builder-transformer the record's own `*_attr!` dispatch answers.
///
/// The dispatch is the one place that knows the component's props, so the arm is
/// written as an attribute with a `when =` half and let the record pick: a prop
/// the component declares takes `__when_<name>`, a painted slot rides the bag to
/// the box that owns paint, and a name that is neither is refused by the record
/// with the message that says where the condition belongs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn component_when_entries(
    cond: &ConditionalAttribute,
    exposed: &HashMap<String, TokenStream2>,
    parent: Option<TokenStream2>,
    has_axes: bool,
    syntax_base: &TokenStream2,
    core: &TokenStream2,
    attr_macro: &syn::Ident,
    fragments: &mut Vec<TokenStream2>,
) -> syn::Result<()> {
    let own = condition_expression(cond, exposed)?;
    let condition = match &parent {
        Some(parent) => quote! { (#parent) && (#own) },
        None => own,
    };
    for attr in &cond.attributes {
        match attr {
            NodeAttribute::Attribute(attr) => {
                let key = node_name_string(&attr.key);
                if key.starts_with('@') {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attributes cannot be declared inside a condition",
                    ));
                }
                if !super::generic::is_prop_name(&key) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: a conditional attribute on a component tag applies a named prop; this name is not one",
                    ));
                }
                crate::primitives::attr::refuse_unbraced_struct_literal(&key, attr)?;
                let key_tokens = super::ast::attribute_key(&key, attr)?;
                let value = attr_value(&key, attr);
                // One closure per arm: each owns its clone of the instance's mask, so several arms
                // on one tag read one handle without moving it.
                let seed = if has_axes {
                    quote! { let __caxes = ::core::clone::Clone::clone(&__caxes); }
                } else {
                    quote! {}
                };
                let prop = format_ident!("{}", key);
                fragments.push(quote! {{
                    #seed
                    let __gate = move || #condition;
                    #attr_macro!(
                        #key_tokens = #value,
                        when = __gate,
                        marker = ::riode_primitives::props::#prop,
                        syntax = #syntax_base,
                        core = #core
                    )
                }});
            }
            NodeAttribute::Conditional(nested) => {
                component_when_entries(
                    nested,
                    exposed,
                    Some(condition.clone()),
                    has_axes,
                    syntax_base,
                    core,
                    attr_macro,
                    fragments,
                )?;
            }
            NodeAttribute::Block(_) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "view!: computed attributes are not supported in component conditions",
                ));
            }
        }
    }
    Ok(())
}

/// The component tag's axis arms: the names its conditions test, the reads
/// against the instance's handle, and the const assertions that fail the build
/// naming an undeclared arm.
pub(crate) fn component_axis_arms(
    el: &Element,
    tag: &str,
) -> (Vec<String>, HashMap<String, TokenStream2>, Vec<TokenStream2>) {
    let mut names: Vec<String> = Vec::new();
    fn walk(cond: &ConditionalAttribute, names: &mut Vec<String>) {
        let mut push = |key: &NodeName| {
            let name = node_name_string(key);
            let Some(name) = super::generic::exposed_name(&name) else {
                return;
            };
            if names.contains(&name) {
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
                walk(nested, names);
            }
        }
    }
    for a in el.attributes() {
        if let NodeAttribute::Conditional(cond) = a {
            walk(cond, &mut names);
        }
    }
    let tag_ident = format_ident!("{}", tag);
    // The node's bits are indexed from the group element's list, not the component's: the mask is
    // attached to the box the body builds, so the element that writes the bits is the one whose
    // order the read must use. The `declares` assertion below still checks the component's own
    // declaration, which is a different question.
    let elements = riode_macro_support::runtime_paths::elements_path();
    let mut cond_exposed = HashMap::new();
    let mut assertions = Vec::new();
    for name in &names {
        let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
        cond_exposed.insert(
            name.clone(),
            quote! {
                __caxes.has(::riode::dsl::axis::bit(
                    #elements::group::AXES,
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
                    "` — declare it as an argument, `#[axe] ",
                    #name_lit,
                    ": bool`"
                )
            );
        });
    }
    (names, cond_exposed, assertions)
}
