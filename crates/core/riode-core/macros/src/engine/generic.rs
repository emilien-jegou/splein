// Responsibility: Uniform lowering for every lowercase tag: `tag::build()` plus attribute setters and child wiring.

use super::ast::{node_name_string, EngineContext};
use super::children::children_segments_vec;
use crate::primitives::attr::{attr_method, attr_value, strip_braces};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::{KeyedAttributeValue, Node, NodeAttribute};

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

pub fn expand(cx: EngineContext) -> syn::Result<TokenStream2> {
    let tag = node_name_string(cx.el.name());
    let tag_ident = format_ident!("{}", tag);

    let mut src_lit: Option<String> = None;
    for a in cx.el.attributes() {
        if let NodeAttribute::Attribute(attr) = a {
            let key = node_name_string(&attr.key);
            if matches!(key.as_str(), "src" | "source" | "graphic") {
                if let Some(s) = extract_literal_str(attr) {
                    src_lit = Some(s);
                }
            }
        }
    }

    let mut out = quote! { #tag_ident::build() };

    for a in cx.el.attributes() {
        if let NodeAttribute::Attribute(attr) = a {
            let key = node_name_string(&attr.key);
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
                    attr_value(&key, attr)
                }
            } else {
                attr_value(&key, attr)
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

    Ok(out)
}
