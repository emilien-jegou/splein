// Responsibility: Build-time value parsers declared by RSX property definitions.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use rstml::node::KeyedAttribute;

type Parser = fn(&KeyedAttribute) -> syn::Result<Option<TokenStream2>>;

struct PropSyntax {
    name: &'static str,
    parse: Parser,
}

macro_rules! define_prop_syntax {
    ($($name:literal => $parser:ident),+ $(,)?) => {
        const DEFINITIONS: &[PropSyntax] = &[
            $(PropSyntax { name: $name, parse: $parser },)+
        ];
    };
}

fn parse_scroll(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some(syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(value),
        ..
    })) = crate::primitives::attr::attr_expr(attr)
    else {
        // Non-string Rust expressions remain the escape hatch for typed values.
        return Ok(None);
    };

    let variant = match value.value().trim().to_ascii_lowercase().as_str() {
        "vertical" | "y" => quote! { Vertical },
        "horizontal" | "x" => quote! { Horizontal },
        "both" | "xy" => quote! { Both },
        invalid => {
            return Err(syn::Error::new(
                value.span(),
                format!(
                    "invalid scroll axis `{invalid}`; expected `vertical`, `horizontal`, or `both`"
                ),
            ));
        }
    };

    Ok(Some(quote! { ::riode::prelude::ScrollAxis::#variant }))
}

define_prop_syntax! {
    "scroll" => parse_scroll,
}

/// Lowers a prop value using its syntax declaration, falling back to ordinary
/// Rust-expression lowering when that prop has no matching parser/input form.
pub fn lower_prop_value(name: &str, attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    DEFINITIONS
        .iter()
        .find(|definition| definition.name == name)
        .map(|definition| (definition.parse)(attr))
        .unwrap_or(Ok(None))
}
