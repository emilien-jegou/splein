// Responsibility: Routes property values through their owning literal parser.

use crate::primitives::attr::{attr_method, attr_value};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::KeyedAttribute;

fn property_call(path: TokenStream2, key: &str, value: TokenStream2) -> TokenStream2 {
    let property = format_ident!("{}", attr_method(key));
    if riode_property_schema::size_property(key).is_some() {
        quote! { #path::#property::__prop!(#property, #value) }
    } else {
        quote! { #path::#property::__prop!(#value) }
    }
}

pub(super) fn lower(target: &str, key: &str, attr: &KeyedAttribute) -> syn::Result<TokenStream2> {
    if matches!(target, "g" | "group") {
        let has_group_syntax = riode_property_schema::group_literal_property(key);
        let is_string_literal = matches!(
            crate::primitives::attr::attr_expr(attr),
            Some(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(_),
                ..
            }))
        );
        let is_stage_array = matches!(key, "material" | "overlay" | "effect")
            && matches!(
                crate::primitives::attr::attr_expr(attr),
                Some(syn::Expr::Array(_))
            );
        let is_material_closure = key == "material"
            && matches!(
                crate::primitives::attr::attr_expr(attr),
                Some(syn::Expr::Closure(_))
            );
        if has_group_syntax && (is_string_literal || is_stage_array || is_material_closure) {
            let target = format_ident!("{target}");
            let value = attr_value(key, attr);
            return Ok(property_call(quote! { #target::syntax }, key, value));
        }
    }
    if target == "text" {
        let is_literal = matches!(
            crate::primitives::attr::attr_expr(attr),
            Some(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(_),
                ..
            }))
        );
        if is_literal || key == "selection_fill" || key == "caret_fill" {
            let value = attr_value(key, attr);
            return Ok(property_call(quote! { text::syntax }, key, value));
        }
    }
    if matches!(target, "img" | "image") {
        if let Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(value),
            ..
        })) = crate::primitives::attr::attr_expr(attr)
        {
            let target = format_ident!("{target}");
            return Ok(property_call(quote! { #target }, key, quote! { #value }));
        }
    }
    Ok(attr_value(key, attr))
}
