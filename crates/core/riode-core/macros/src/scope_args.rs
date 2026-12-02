// Responsibility: The `#[component(...)]` attribute grammar — scope path, instance name.

use proc_macro::TokenStream;
use syn::parse::Parser;

#[derive(Default)]
pub(crate) struct ScopeArgs {
    pub(crate) path: Option<syn::Path>,
    pub(crate) name: Option<syn::LitStr>,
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
                } else {
                    return Err(syn::Error::new_spanned(
                        ident,
                        "unknown option, expected `name = ...` or `scope = ...`",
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

