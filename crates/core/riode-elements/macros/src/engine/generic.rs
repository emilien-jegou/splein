// Responsibility: Uniform lowering for every lowercase tag: `tag::build()` plus attribute setters and child wiring.

use super::ast::{condition_expression, node_name_string, EngineContext};
use super::children::children_segments_vec;
use crate::primitives::attr::{attr_method, attr_value, strip_braces};
use crate::primitives::prop_syntax::lower_prop_value;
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

fn validate_size_literal(key: &str, value: &str) -> syn::Result<()> {
    if key == "ratio" {
        let value = value.trim();
        let valid = if let Some((a, b)) = value.split_once('/').or_else(|| value.split_once(':')) {
            a.trim().parse::<f32>().is_ok() && b.trim().parse::<f32>().is_ok_and(|b| b != 0.0)
        } else {
            value.parse::<f32>().is_ok()
        };
        if valid {
            return Ok(());
        }
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("view!: invalid aspect ratio `{value}`; use a number, `a/b`, or `a:b`"),
        ));
    }
    if !matches!(key, "w" | "width" | "h" | "height") {
        return Ok(());
    }
    let value = value.trim();
    let valid = matches!(value, "fill" | "stretch" | "fit" | "fold")
        || value.parse::<f32>().is_ok()
        || value
            .strip_suffix('%')
            .is_some_and(|n| n.parse::<f32>().is_ok());
    if valid {
        Ok(())
    } else {
        Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!(
                "view!: invalid size `{value}`; use fill, fit, fold, a pixel value, or a percentage"
            ),
        ))
    }
}

fn prop_value(key: &str, attr: &rstml::node::KeyedAttribute) -> syn::Result<TokenStream2> {
    Ok(lower_prop_value(key, attr)?.unwrap_or_else(|| attr_value(key, attr)))
}

pub fn is_group_builtin(key: &str) -> bool {
    matches!(
        key,
        "key"
            | "width"
            | "height"
            | "w"
            | "h"
            | "aspect_ratio"
            | "transform"
            | "shape"
            | "material"
            | "overlay"
            | "effect"
            | "margin"
            | "padding"
            | "clip"
            | "is_overlay"
            | "absolute"
            | "anchor"
            | "z_index"
            | "z"
            | "scroll_offset_x"
            | "scroll_offset_y"
            | "scroll"
            | "scrollable"
            | "overscroll"
            | "isolate_children"
            | "x"
            | "y"
            | "direction"
            | "alignment"
            | "distribution"
            | "flow_wrap"
            | "layout_presence"
            | "visible"
            | "material_opt"
            | "bind_ref"
            | "hit_test"
            | "attach"
            | "col"
            | "row"
            | "align"
            | "align_h"
            | "align_v"
            | "gap"
            | "gap_x"
            | "gap_y"
            | "p"
            | "px"
            | "py"
            | "pt"
            | "pb"
            | "pl"
            | "pr"
            | "m"
            | "mx"
            | "my"
            | "mt"
            | "mb"
            | "ml"
            | "mr"
            | "on_click"
            | "on_pointer_down"
            | "on_pointer_up"
            | "on_pointer_move"
            | "on_pointer_enter"
            | "on_pointer_leave"
            | "on_drag_start"
            | "on_drag_step"
            | "on_drag_end"
            | "on_wheel"
            | "on_key"
            | "on_click_handled"
            | "on_pointer_down_handled"
            | "on_pointer_up_handled"
            | "on_pointer_move_handled"
            | "on_pointer_enter_handled"
            | "on_pointer_leave_handled"
            | "on_drag_start_handled"
            | "on_drag_step_handled"
            | "on_drag_end_handled"
            | "on_wheel_handled"
            | "on_key_handled"
    )
}

fn is_text_named_prop(key: &str) -> bool {
    key.starts_with("text_")
}

#[cfg(test)]
mod builtin_tests {
    use super::is_group_builtin;

    #[test]
    fn all_group_builder_and_shorthand_names_bypass_prop_resolution() {
        let names = [
            "key",
            "width",
            "height",
            "w",
            "h",
            "aspect_ratio",
            "transform",
            "shape",
            "material",
            "overlay",
            "effect",
            "margin",
            "padding",
            "clip",
            "is_overlay",
            "absolute",
            "anchor",
            "z_index",
            "z",
            "scroll_offset_x",
            "scroll_offset_y",
            "scroll",
            "scrollable",
            "overscroll",
            "isolate_children",
            "x",
            "y",
            "direction",
            "alignment",
            "distribution",
            "flow_wrap",
            "layout_presence",
            "visible",
            "material_opt",
            "bind_ref",
            "hit_test",
            "attach",
            "col",
            "row",
            "align",
            "align_h",
            "align_v",
            "gap",
            "gap_x",
            "gap_y",
            "p",
            "px",
            "py",
            "pt",
            "pb",
            "pl",
            "pr",
            "m",
            "mx",
            "my",
            "mt",
            "mb",
            "ml",
            "mr",
            "on_click",
            "on_pointer_down",
            "on_pointer_up",
            "on_pointer_move",
            "on_pointer_enter",
            "on_pointer_leave",
            "on_drag_start",
            "on_drag_step",
            "on_drag_end",
            "on_wheel",
            "on_key",
            "on_click_handled",
            "on_pointer_down_handled",
            "on_pointer_up_handled",
            "on_pointer_move_handled",
            "on_pointer_enter_handled",
            "on_pointer_leave_handled",
            "on_drag_start_handled",
            "on_drag_step_handled",
            "on_drag_end_handled",
            "on_wheel_handled",
            "on_key_handled",
        ];
        for name in names {
            assert!(
                is_group_builtin(name),
                "missing built-in classification: {name}"
            );
        }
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
                if key.starts_with('@') {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attributes cannot be declared inside a conditional",
                    ));
                }
                let is_conditional_layout = matches!(target, "g" | "group")
                    && matches!(
                        key.as_str(),
                        "visible"
                            | "width"
                            | "height"
                            | "z"
                            | "z_index"
                            | "x"
                            | "y"
                            | "transform"
                            | "scroll_offset_x"
                            | "scroll_offset_y"
                            | "margin"
                            | "padding"
                            | "direction"
                            | "alignment"
                            | "distribution"
                            | "flow_wrap"
                            | "clip"
                            | "absolute"
                            | "anchor"
                            | "aspect_ratio"
                            | "scrollable"
                            | "scroll"
                            | "overscroll"
                            | "isolate_children"
                            | "is_overlay"
                            | "col"
                            | "row"
                            | "align"
                            | "align_h"
                            | "align_v"
                            | "gap"
                            | "gap_x"
                            | "gap_y"
                            | "p"
                            | "px"
                            | "py"
                            | "pt"
                            | "pb"
                            | "pl"
                            | "pr"
                            | "m"
                            | "mx"
                            | "my"
                            | "mt"
                            | "mb"
                            | "ml"
                            | "mr"
                    );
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
                let value = prop_value(&key, attr)?;
                let condition = parent_condition.as_ref().ok_or_else(|| {
                    syn::Error::new_spanned(attr, "view!: missing conditional predicate")
                })?;
                if matches!(target, "g" | "group") && key == "visible" {
                    lowered.push(quote! { .visible_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "width" {
                    lowered.push(quote! { .width_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "height" {
                    lowered.push(quote! { .height_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && matches!(key.as_str(), "z" | "z_index") {
                    lowered.push(quote! { .z_index_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "x" {
                    lowered.push(quote! { .x_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "y" {
                    lowered.push(quote! { .y_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "transform" {
                    lowered.push(quote! { .transform_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "scroll_offset_x" {
                    lowered.push(quote! { .scroll_offset_x_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "scroll_offset_y" {
                    lowered.push(quote! { .scroll_offset_y_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "margin" {
                    lowered.push(quote! { .margin_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "padding" {
                    lowered.push(quote! { .padding_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "direction" {
                    lowered.push(quote! { .direction_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "alignment" {
                    lowered.push(quote! { .alignment_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "distribution" {
                    lowered.push(quote! { .distribution_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "flow_wrap" {
                    lowered.push(quote! { .flow_wrap_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "clip" {
                    lowered.push(quote! { .clip_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "absolute" {
                    lowered.push(quote! { .absolute_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "anchor" {
                    lowered.push(quote! { .anchor_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "aspect_ratio" {
                    lowered.push(quote! { .aspect_ratio_when(move || #condition, #value) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "col" {
                    lowered.push(quote! { .col_when(move || #condition) });
                    continue;
                }
                if matches!(target, "g" | "group") && key == "row" {
                    lowered.push(quote! { .row_when(move || #condition) });
                    continue;
                }
                if matches!(target, "g" | "group") && is_conditional_layout {
                    let method_name = attr_method(&key);
                    let method = format_ident!("{}_when", method_name);
                    lowered.push(quote! { .#method(move || #condition, #value) });
                    continue;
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
            if let Some(value) = extract_literal_str(attr) {
                validate_size_literal(&key, &value)?;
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
                let value = prop_value(&key, attr)?;
                out = quote! { #out.prop::<#prop>(#value) };
                continue;
            }
            if tag == "text" && is_text_named_prop(&key) {
                let prop = format_ident!("{}", key);
                let value = prop_value(&key, attr)?;
                out = quote! { #out.prop::<#prop>(#value) };
                continue;
            }
            let method = format_ident!("{}", attr_method(&key));
            let val = if matches!(attr.possible_value, KeyedAttributeValue::None) {
                match key.as_str() {
                    "col" | "row" => quote! {},
                    _ => quote! { true },
                }
            } else if let Some(s) = &src_lit {
                if matches!(key.as_str(), "src" | "source" | "graphic") {
                    quote! { ::riode::bake_src!(#s) }
                } else {
                    prop_value(&key, attr)?
                }
            } else {
                prop_value(&key, attr)?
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
