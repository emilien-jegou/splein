// Responsibility: Routes property values through their owning literal parser.

use crate::primitives::attr::{attr_method, attr_value};
use crate::runtime_paths::elements_path;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use rstml::node::KeyedAttribute;

fn property_call(path: TokenStream2, key: &str, value: TokenStream2) -> TokenStream2 {
    let property = format_ident!("{}", attr_method(key));
    if super::super::schema::size_property(key).is_some() {
        quote! { #path::#property::__prop!(#property, #value) }
    } else {
        quote! { #path::#property::__prop!(#value) }
    }
}

/// Refuses an integer colour that carries alpha it cannot carry.
///
/// `fill=0x18181BCC` reads as `#18181B` at full opacity: `Color::from(u32)` keeps 24 bits and
/// forces `a = 1.0`, so the `CC` is painted as *blue*, not as alpha. The string grammar is the one
/// spelling that can say alpha, so the integer form is refused where it is written rather than
/// quietly flattened. Values up to `0xFFFFFF` are unambiguous and keep working.
fn refuse_alpha_digit_color(key: &str, attr: &KeyedAttribute) -> syn::Result<()> {
    if !super::super::schema::color_property(key) {
        return Ok(());
    }
    let Some(syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Int(int),
        ..
    })) = crate::primitives::attr::attr_expr(attr)
    else {
        return Ok(());
    };
    let Ok(value) = int.base10_parse::<u64>() else {
        return Ok(());
    };
    if value <= 0xFF_FFFF {
        return Ok(());
    }
    Err(syn::Error::new(
        int.span(),
        format!(
            "`{key}={value:#X}` drops its alpha: an integer colour keeps 24 bits. Write it as a \
             string — `{key}=\"#{value:08X}\"` — or drop the last two digits."
        ),
    ))
}

pub(super) fn lower(target: &str, key: &str, attr: &KeyedAttribute) -> syn::Result<TokenStream2> {
    refuse_alpha_digit_color(key, attr)?;
    crate::primitives::attr::refuse_unbraced_struct_literal(key, attr)?;
    if super::super::schema::is_group_tag(target) {
        let is_string_literal = matches!(
            crate::primitives::attr::attr_expr(attr),
            Some(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(_),
                ..
            }))
        );
        // `text:` carries the text element's grammar: `text:color="#fff"` parses through
        // `text::syntax::color`, the same parser `<text color="#fff">` uses. One grammar,
        // two tags — a container cannot drift from its own text element.
        if let Some(name) = key.strip_prefix("text:") {
            if is_string_literal && super::super::schema::text_literal_prop(name) {
                let property = format_ident!("{}", attr_method(name));
                let value = attr_value(key, attr);
                let elements = elements_path();
                return Ok(quote! { #elements::text::syntax::#property::__prop!(#value) });
            }
        }
        let method_name = attr_method(key);
        let has_group_syntax = super::super::schema::group_literal_property(key)
            || super::super::schema::group_literal_property(&method_name);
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
            let value = attr_value(key, attr);
            let elements = elements_path();
            return Ok(property_call(
                quote! { #elements::group::syntax },
                key,
                value,
            ));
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
            let elements = elements_path();
            return Ok(property_call(
                quote! { #elements::text::syntax },
                key,
                value,
            ));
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
