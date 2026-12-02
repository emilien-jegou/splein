// Responsibility: The `#[component(...)]` attribute grammar — scope path, instance name, axes.

use proc_macro::TokenStream;
use syn::parse::Parser;

#[derive(Default)]
pub(crate) struct ScopeArgs {
    pub(crate) path: Option<syn::Path>,
    pub(crate) name: Option<syn::LitStr>,
    /// T5.8: the axis states the component's tag offers —
    /// `axes(hovered, pressed)`. Each name must be an engine axis; the
    /// declaration order is the bit order.
    pub(crate) axes: Vec<syn::Ident>,
}

pub(crate) fn parse_scope_arg(attr: TokenStream) -> syn::Result<ScopeArgs> {
    if attr.is_empty() {
        return Ok(ScopeArgs::default());
    }

    let parser = |input: syn::parse::ParseStream| -> syn::Result<ScopeArgs> {
        let mut out = ScopeArgs::default();

        while !input.is_empty() {
            if input.peek(syn::Ident) {
                let ident: syn::Ident = input.parse()?;
                if ident == "name" {
                    input.parse::<syn::Token![=]>()?;
                    let lit: syn::LitStr = input.parse()?;
                    out.name = Some(lit);
                } else if ident == "scope" {
                    input.parse::<syn::Token![=]>()?;
                    let path: syn::Path = input.parse()?;
                    out.path = Some(path);
                } else if ident == "axes" {
                    let list;
                    syn::parenthesized!(list in input);
                    while !list.is_empty() {
                        out.axes.push(list.parse::<syn::Ident>()?);
                        if !list.is_empty() {
                            list.parse::<syn::Token![,]>()?;
                        }
                    }
                    if out.axes.is_empty() {
                        return Err(syn::Error::new_spanned(
                            ident,
                            "axes(...) lists at least one axis name",
                        ));
                    }
                } else {
                    return Err(syn::Error::new_spanned(
                        ident,
                        "unknown option, expected `name = ...`, `scope = ...`, or `axes(...)`",
                    ));
                }
            }

            if input.peek(syn::Token![,]) {
                input.parse::<syn::Token![,]>()?;
            } else {
                break;
            }
        }

        Ok(out)
    };

    parser.parse(attr)
}

