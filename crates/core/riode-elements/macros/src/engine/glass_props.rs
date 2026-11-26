// Responsibility: Lower concise `glass={{ field: value }}` values before
// RSTML parses them as Rust expressions.

use proc_macro2::{Delimiter, Group, TokenStream as TokenStream2, TokenTree};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, Token};

struct Field {
    name: Ident,
    _colon: Token![:],
    value: Expr,
}

impl Parse for Field {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        Ok(Self {
            name: input.parse()?,
            _colon: input.parse()?,
            value: input.parse()?,
        })
    }
}

struct Fields(Punctuated<Field, Token![,]>);

impl Parse for Fields {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        Ok(Self(Punctuated::parse_terminated(input)?))
    }
}

/// Rewrites the intentionally non-Rust object shorthand into a named builder
/// expression, preserving all normal Rust expressions for other `glass=`
/// values unchanged.
pub(super) fn rewrite(tokens: TokenStream2) -> syn::Result<TokenStream2> {
    let input: Vec<TokenTree> = tokens.into_iter().collect();
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;

    while index < input.len() {
        if is_tag_open(&input, index) {
            if let Some(end) = crate::engine::flow_util::find_header_end(&input, index) {
                let mut header = input[index..=end].to_vec();
                rewrite_header(&mut header)?;
                output.extend(header);
                index = end + 1;
                continue;
            }
        }
        output.push(input[index].clone());
        index += 1;
    }

    Ok(output.into_iter().collect())
}

fn is_tag_open(tokens: &[TokenTree], index: usize) -> bool {
    matches!(tokens.get(index), Some(TokenTree::Punct(p)) if p.as_char() == '<')
        && matches!(tokens.get(index + 1), Some(TokenTree::Ident(tag)) if tag == "g" || tag == "group")
        && !matches!(tokens.get(index + 2), Some(TokenTree::Punct(p)) if p.as_char() == '/')
}

fn rewrite_header(header: &mut [TokenTree]) -> syn::Result<()> {
    let mut index = 2;
    while index + 2 < header.len() {
        let is_glass_key = matches!(&header[index], TokenTree::Ident(name) if name == "glass");
        let is_assignment =
            matches!(header.get(index + 1), Some(TokenTree::Punct(p)) if p.as_char() == '=');
        if is_glass_key && is_assignment {
            if let Some(TokenTree::Group(outer)) = header.get(index + 2) {
                if outer.delimiter() == Delimiter::Brace {
                    let outer_tokens: Vec<TokenTree> = outer.stream().into_iter().collect();
                    if let [TokenTree::Group(object)] = outer_tokens.as_slice() {
                        if object.delimiter() == Delimiter::Brace {
                            let fields: Fields = syn::parse2(object.stream())?;
                            let expression = builder_expression(fields)?;
                            let mut replacement = Group::new(Delimiter::Brace, expression);
                            replacement.set_span(outer.span());
                            header[index + 2] = TokenTree::Group(replacement);
                        }
                    }
                }
            }
            index += 3;
        } else {
            index += 1;
        }
    }
    Ok(())
}

fn builder_expression(fields: Fields) -> syn::Result<TokenStream2> {
    let mut setters = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for field in fields.0 {
        let name = field.name.to_string();
        let value = field.value;
        // The backend selector is the one setting that is not a float: it names
        // a `GlassBackend` variant rather than a number.
        if name == "backend" {
            if !seen.insert(name.clone()) {
                return Err(syn::Error::new_spanned(
                    field.name,
                    "glass setting `backend` was specified more than once",
                ));
            }
            let variant = match value {
                Expr::Path(path) => path,
                other => {
                    return Err(syn::Error::new_spanned(
                        other,
                        "glass `backend` names a variant: Baseline or Verbatim",
                    ));
                }
            };
            setters.push(quote! {
                .backend(::riode_primitives::primitives::glass::GlassBackend::#variant)
            });
            continue;
        }
        let canonical = match name.as_str() {
            "light_angle" | "angle" => "light_angle",
            "light_intensity" | "light" | "sheen" => "light_intensity",
            "refraction" | "depth" | "dispersion" | "frost" | "splay" => name.as_str(),
            _ => {
                return Err(syn::Error::new_spanned(
                    field.name,
                    "unknown glass setting; use light_angle, light_intensity, refraction, depth, dispersion, frost, splay, or backend",
                ));
            }
        };
        if !seen.insert(canonical.to_owned()) {
            return Err(syn::Error::new_spanned(
                field.name,
                format!("glass setting `{canonical}` was specified more than once"),
            ));
        }
        let setter = format_ident!("{canonical}");
        setters.push(quote! { .#setter((#value) as f32) });
    }

    Ok(quote! {
        ::riode::reactive::prop::Prop::Static(
            ::riode_primitives::primitives::glass::Glass::builder()
            #(#setters)*
            .build()
        )
    })
}
