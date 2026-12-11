// Responsibility: Derives the shared builder and literal-parser plumbing for leaf elements.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_quote, Data, DeriveInput, Fields, Path};

fn collect_field_outputs(
    fields: &syn::punctuated::Punctuated<syn::Field, syn::Token![,]>,
    generate_build: bool,
) -> syn::Result<(Vec<TokenStream>, Vec<TokenStream>)> {
    let mut defaults = Vec::new();
    let mut parsers = Vec::new();
    for field in fields {
        let ident = field
            .ident
            .as_ref()
            .ok_or_else(|| syn::Error::new_spanned(field, "expected named field"))?;
        if ident == "props" {
            defaults.push(quote! { props: ::core::default::Default::default() });
            continue;
        }
        let mut parser = None;
        let mut default = None;
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("prop"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("const_parser") {
                    parser = Some(meta.value()?.parse::<Path>()?);
                } else if meta.path.is_ident("default") {
                    default = Some(meta.value()?.parse::<syn::Expr>()?);
                }
                Ok(())
            })?;
        }
        if generate_build {
            let default = default.ok_or_else(|| {
                syn::Error::new_spanned(
                    field,
                    "LeafElement fields require `#[prop(default = ...)]`",
                )
            })?;
            defaults.push(quote! { #ident: #default });
        }
        let ty = &field.ty;
        let parse_fn = format_ident!("__parse_{}", ident);
        parsers.push(match parser {
            Some(parser) => quote! {
                #[doc(hidden)]
                pub const fn #parse_fn(value: &'static str) -> #ty {
                    #parser(value)
                }
            },
            None => quote! {
                #[doc(hidden)]
                pub const fn #parse_fn(value: &'static str) -> &'static str {
                    value
                }
            },
        });
    }
    Ok((defaults, parsers))
}

pub(crate) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let mut core_path: Path = parse_quote!(::riode);
    let mut generate_build = true;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("leaf_element"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("core") {
                core_path = meta.value()?.parse()?;
                Ok(())
            } else if meta.path.is_ident("build") {
                generate_build = meta.value()?.parse::<syn::LitBool>()?.value;
                Ok(())
            } else {
                Err(meta.error("expected `core = path` or `build = bool`"))
            }
        })?;
    }

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    name,
                    "LeafElement requires a struct with named fields",
                ))
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                name,
                "LeafElement only supports structs",
            ))
        }
    };

    let props = fields
        .iter()
        .find(|field| field.ident.as_ref().is_some_and(|ident| ident == "props"))
        .ok_or_else(|| {
            syn::Error::new_spanned(name, "LeafElement requires a `props: PrimitiveProps` field")
        })?;
    let props_ident = props.ident.as_ref().expect("named field");

    let (defaults, parsers) = collect_field_outputs(fields, generate_build)?;

    let build = generate_build.then(|| {
        quote! {
            pub fn build() -> #name {
                #name { #(#defaults,)* }
            }
        }
    });

    Ok(quote! {
        #build
        impl #name {
            #(#parsers)*
        }

        impl #core_path::dsl::core_props::HasCoreProps for #name {
            fn core_props(&self) -> &#core_path::dsl::core_props::CoreProps {
                &self.#props_ident.core
            }
        }

        impl #core_path::dsl::core_props::CoreElement for #name {
            fn core_props_mut(&mut self) -> &mut #core_path::dsl::core_props::CoreProps {
                &mut self.#props_ident.core
            }
        }

        impl #core_path::dsl::primitive::PrimitiveBuilder for #name {
            fn leaf(&mut self) -> &mut #core_path::dsl::primitive::PrimitiveProps {
                &mut self.#props_ident
            }
        }

        impl #core_path::dsl::IntoElement for #name {
            fn into_element(self) -> #core_path::dsl::element::Element {
                #core_path::dsl::element::Element::new(self.into_leaf())
            }
        }
    })
}
