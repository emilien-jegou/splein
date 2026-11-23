// Responsibility: Uniform lowering for every lowercase tag: `tag::build()` plus attribute setters and child wiring.

use super::ast::{condition_expression, node_name_string, EngineContext};
use super::children::children_segments_vec;
use super::prop_value::lower as lower_prop_value;
use crate::primitives::attr::{attr_method, attr_value, strip_braces};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{KeyedAttributeValue, Node, NodeAttribute};
use std::collections::HashMap;
use syn::spanned::Spanned;

fn extract_literal_str(attr: &rstml::node::KeyedAttribute) -> Option<String> {
    use crate::primitives::attr::attr_expr;
    match attr_expr(attr) {
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(s),
            ..
        })) => Some(s.value()),
        _ => None,
    }
}

pub fn is_group_builtin(key: &str) -> bool {
    riode_property_schema::group_builtin(key)
}

fn is_text_named_prop(key: &str) -> bool {
    key.starts_with("text_")
}

fn is_builtin_element(tag: &str) -> bool {
    matches!(tag, "g" | "group" | "text" | "img" | "image" | "svg")
}

fn reject_longhand(target: &str, name: &str, span: impl quote::ToTokens) -> syn::Result<()> {
    if let Some(short) = riode_property_schema::removed_longhand(target, name) {
        return Err(syn::Error::new_spanned(
            span,
            format!("`{name}` is no longer a property; use `{short}`"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod builtin_tests {
    use super::is_group_builtin;

    #[test]
    fn builtin_and_custom_properties_remain_distinct() {
        assert!(is_group_builtin(
            riode_property_schema::SizeProperty::W.name()
        ));
        assert!(is_group_builtin("on_click"));
        assert!(!is_group_builtin("fill"));
        assert!(!is_group_builtin("custom_property"));
    }
}

fn is_prop_name(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn prop_name_check(prop: &syn::Ident) -> TokenStream2 {
    quote! {
        const _: () = {
            const fn same_name(a: &str, b: &str) -> bool {
                let a = a.as_bytes();
                let b = b.as_bytes();
                if a.len() != b.len() {
                    return false;
                }
                let mut i = 0;
                while i < a.len() {
                    if a[i] != b[i] {
                        return false;
                    }
                    i += 1;
                }
                true
            }
            assert!(
                same_name(
                    <#prop as ::riode::dsl::GroupViewProp>::NAME,
                    stringify!(#prop)
                ),
                "view!: prop marker NAME must match its tag name"
            );
        };
    }
}

fn lower_conditional_attributes(
    attributes: &[NodeAttribute],
    target: &str,
    parent_condition: Option<TokenStream2>,
    exposed: &HashMap<String, TokenStream2>,
    prop_checks: &mut Vec<TokenStream2>,
) -> syn::Result<Vec<TokenStream2>> {
    let mut lowered = Vec::new();
    for attribute in attributes {
        match attribute {
            NodeAttribute::Attribute(attr) => {
                let key = node_name_string(&attr.key);
                reject_longhand(target, &key, &attr.key)?;
                if key.starts_with('@') {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attributes cannot be declared inside a conditional",
                    ));
                }
                let is_conditional_layout = matches!(target, "g" | "group")
                    && riode_property_schema::conditional_group_property(&key).is_some();
                if (matches!(target, "g" | "group")
                    && is_group_builtin(&key)
                    && !is_conditional_layout)
                    || (target == "text" && !is_text_named_prop(&key))
                {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: this element target does not support the conditional assignment",
                    ));
                }
                if !is_prop_name(&key) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: conditional prop names must be snake_case Rust identifiers",
                    ));
                }
                let prop = format_ident!("{}", key);
                if matches!(target, "g" | "group") && !is_conditional_layout {
                    prop_checks.push(prop_name_check(&prop));
                }
                let value = lower_prop_value(target, &key, attr)?;
                let condition = parent_condition.as_ref().ok_or_else(|| {
                    syn::Error::new_spanned(attr, "view!: missing conditional predicate")
                })?;
                if matches!(target, "g" | "group") {
                    if let Some(property) = riode_property_schema::conditional_group_property(&key)
                    {
                        let method = format_ident!("{}_when", property.setter);
                        if property.takes_value {
                            lowered.push(quote! { .#method(move || #condition, #value) });
                        } else {
                            lowered.push(quote! { .#method(move || #condition) });
                        }
                        continue;
                    }
                }
                lowered.push(quote! { .prop_when::<#prop>(move || #condition, #value) });
            }
            NodeAttribute::Conditional(conditional) => {
                let own_condition = condition_expression(conditional, exposed)?;
                let condition = match &parent_condition {
                    Some(parent) => quote! { (#parent) && (#own_condition) },
                    None => own_condition,
                };
                lowered.extend(lower_conditional_attributes(
                    &conditional.attributes,
                    target,
                    Some(condition),
                    exposed,
                    prop_checks,
                )?);
            }
            NodeAttribute::Block(_) => {
                return Err(syn::Error::new_spanned(
                    attribute,
                    "view!: Rust attribute blocks are not supported inside conditional declarations",
                ));
            }
        }
    }
    Ok(lowered)
}

pub fn expand(cx: EngineContext) -> syn::Result<TokenStream2> {
    let tag = node_name_string(cx.el.name());
    let tag_ident = format_ident!("{}", tag);

    let mut src_lit: Option<String> = None;
    let mut seen_props = std::collections::HashSet::new();
    let mut prop_types = Vec::new();
    let mut exposed_values = HashMap::new();
    for a in cx.el.attributes() {
        if let NodeAttribute::Attribute(attr) = a {
            let key = node_name_string(&attr.key);
            reject_longhand(&tag, &key, &attr.key)?;
            if key.starts_with('@') {
                if !matches!(tag.as_str(), "g" | "group" | "text") {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attributes are unsupported on this element",
                    ));
                }
                let name = &key[1..];
                if !is_prop_name(name) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attribute names must be snake_case identifiers after `@`",
                    ));
                }
                if exposed_values
                    .insert(name.to_owned(), attr_value(name, attr))
                    .is_some()
                {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!("view!: exposed attribute `@{name}` is assigned more than once"),
                    ));
                }
                continue;
            }
            let method_name = attr_method(&key);
            let is_builtin = is_group_builtin(&key) || is_group_builtin(&method_name);
            let is_named_prop = (matches!(tag.as_str(), "g" | "group") && !is_builtin)
                || (tag == "text" && is_text_named_prop(&key));
            if is_named_prop {
                if !is_prop_name(&key) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: named prop names must be snake_case Rust identifiers",
                    ));
                }
                if !seen_props.insert(key.clone()) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!("view!: prop `{key}` is assigned more than once in this scope"),
                    ));
                }
                if matches!(tag.as_str(), "g" | "group") {
                    prop_types.push(format_ident!("{}", key));
                }
            }
            if matches!(key.as_str(), "src" | "source" | "graphic") {
                if let Some(s) = extract_literal_str(attr) {
                    src_lit = Some(s);
                }
            }
        }
    }

    let mut out = quote! { #tag_ident::build() };
    let mut prop_checks = Vec::new();
    for prop in &prop_types {
        prop_checks.push(prop_name_check(prop));
    }
    for left in 0..prop_types.len() {
        for right in (left + 1)..prop_types.len() {
            let lhs = &prop_types[left];
            let rhs = &prop_types[right];
            prop_checks.push(quote! {
                const _: () = {
                    const fn same_group(a: &str, b: &str) -> bool {
                        let a = a.as_bytes();
                        let b = b.as_bytes();
                        if a.len() != b.len() {
                            return false;
                        }
                        let mut i = 0;
                        while i < a.len() {
                            if a[i] != b[i] {
                                return false;
                            }
                            i += 1;
                        }
                        true
                    }
                    match (
                        <#lhs as ::riode::dsl::GroupViewProp>::EXCLUSIVE,
                        <#rhs as ::riode::dsl::GroupViewProp>::EXCLUSIVE,
                    ) {
                        (Some(a), Some(b)) => assert!(
                            !same_group(a, b),
                            "view!: props in the same exclusive group cannot be used in one scope"
                        ),
                        _ => {}
                    }
                };
            });
        }
    }

    let mut conditional_prop_checks = Vec::new();
    for a in cx.el.attributes() {
        if let NodeAttribute::Conditional(conditional) = a {
            if !matches!(tag.as_str(), "g" | "group" | "text") {
                return Err(syn::Error::new_spanned(
                    conditional,
                    "view!: conditional declarations are unsupported on this element",
                ));
            }
            let lowered = lower_conditional_attributes(
                &[NodeAttribute::Conditional(conditional.clone())],
                &tag,
                None,
                &exposed_values,
                &mut conditional_prop_checks,
            )?;
            for operation in lowered {
                out = quote! { #out #operation };
            }
            continue;
        }
        if let NodeAttribute::Attribute(attr) = a {
            let key = node_name_string(&attr.key);
            if let Some(name) = key.strip_prefix('@') {
                let name_lit = syn::LitStr::new(name, attr.key.span());
                let value = attr_value(name, attr);
                out = quote! { #out.expose(#name_lit, #value) };
                continue;
            }
            let method_name = attr_method(&key);
            let is_builtin = is_group_builtin(&key) || is_group_builtin(&method_name);
            if matches!(tag.as_str(), "g" | "group") && !is_builtin {
                if !is_prop_name(&key) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: named prop names must be snake_case Rust identifiers",
                    ));
                }
                let prop = format_ident!("{}", key);
                let value = lower_prop_value(&tag, &key, attr)?;
                out = quote! { #out.prop::<#prop>(#value) };
                continue;
            }
            if tag == "text" && is_text_named_prop(&key) {
                let prop = format_ident!("{}", key);
                let value = lower_prop_value(&tag, &key, attr)?;
                out = quote! { #out.prop::<#prop>(#value) };
                continue;
            }
            let method = format_ident!("{}", attr_method(&key));
            let val = if matches!(attr.possible_value, KeyedAttributeValue::None) {
                match key.as_str() {
                    "col" | "row" => quote! {},
                    _ => quote! { true },
                }
            } else if !is_builtin_element(&tag)
                && matches!(
                    crate::primitives::attr::attr_expr(attr),
                    Some(syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(_),
                        ..
                    }))
                )
            {
                let parser = format_ident!("__parse_{}", method);
                let value = attr_value(&key, attr);
                quote! { const { #tag_ident::Element::#parser(#value) } }
            } else if let Some(s) = &src_lit {
                if matches!(key.as_str(), "src" | "source" | "graphic") {
                    quote! { ::riode::bake_src!(#s) }
                } else {
                    lower_prop_value(&tag, &key, attr)?
                }
            } else {
                lower_prop_value(&tag, &key, attr)?
            };
            if matches!(attr.possible_value, KeyedAttributeValue::None)
                && matches!(key.as_str(), "col" | "row")
            {
                out = quote! { #out.#method() };
            } else {
                out = quote! { #out.#method(#val) };
            }
        }
    }

    if !cx.el.children.is_empty() {
        let has_control = cx.el.children.iter().any(super::children::is_control_child);
        let all_text = cx
            .el
            .children
            .iter()
            .all(|c| matches!(c, Node::Text(_) | Node::Block(_)));

        if all_text && !has_control {
            for child in &cx.el.children {
                let val = match child {
                    Node::Text(t) => {
                        let s = t.value_string();
                        quote! { #s }
                    }
                    Node::Block(b) => match b {
                        rstml::node::NodeBlock::ValidBlock(blk) => strip_braces(blk),
                        other => quote! { #other },
                    },
                    _ => unreachable!(),
                };
                out = quote! { #out.child(#val) };
            }
        } else {
            let kids = children_segments_vec(&cx.el.children, cx.flow)?;
            out = quote! { #out.child_segments(#kids) };
        }
    }

    prop_checks.extend(conditional_prop_checks);
    if prop_checks.is_empty() {
        Ok(out)
    } else {
        Ok(quote! {{
            #(#prop_checks)*
            #out
        }})
    }
}
