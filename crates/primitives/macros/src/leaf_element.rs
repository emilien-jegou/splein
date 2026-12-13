// Responsibility: Derives the shared builder and literal-parser plumbing for leaf elements.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_quote, Data, DeriveInput, Fields, Path};

/// What one struct's fields generate: the `build()` defaults, the literal parsers, and the fluent
/// setters a field opted into.
struct FieldOutputs {
    defaults: Vec<TokenStream>,
    parsers: Vec<TokenStream>,
    setters: Vec<TokenStream>,
}

fn collect_field_outputs(
    fields: &syn::punctuated::Punctuated<syn::Field, syn::Token![,]>,
    generate_build: bool,
) -> syn::Result<FieldOutputs> {
    let mut defaults = Vec::new();
    let mut parsers = Vec::new();
    let mut setters = Vec::new();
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
        let mut setter = false;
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
                } else if meta.path.is_ident("setter") {
                    setter = true;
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
        if setter {
            // The fluent door every shipped tag has. Opt-in per field, because a leaf with a
            // hand-written builder of the same name (`<img>`'s `fit`) would otherwise generate a
            // second method with one signature — a compile error in this crate, which no author of
            // an application leaf should have to discover.
            setters.push(quote! {
                /// Sets this element's own word, in the chain a shipped tag uses.
                pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                    self.#ident = value.into();
                    self
                }
            });
        }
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
    Ok(FieldOutputs {
        defaults,
        parsers,
        setters,
    })
}

pub(crate) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let mut core_path: Path = parse_quote!(::riode);
    let mut generate_build = true;
    let mut tag_reachable = false;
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
            } else if meta.path.is_ident("tag") {
                tag_reachable = true;
                Ok(())
            } else {
                Err(meta.error("expected `core = path`, `build = bool` or `tag`"))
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

    let FieldOutputs {
        defaults,
        parsers,
        setters,
    } = collect_field_outputs(fields, generate_build)?;

    // An associated function, not a free one: the free spelling made "one leaf per module" a rule an
    // author discovered by compiler error, because two `build()`s in one module collide.
    let build = generate_build.then(|| {
        quote! {
            /// Every field at its declared default — the door a leaf is built through.
            pub fn build() -> Self {
                Self { #(#defaults,)* }
            }
        }
    });
    // A free `build()` for a leaf the `view!` lowering reaches **by module path** (`img::build()`,
    // `hello::build()`): a tag row names a module, and an unknown lowercase tag is an element module in
    // scope, so both doors call a free function. Opt-in, because two leaves in one module cannot both
    // have one — and an application that ships one leaf as a tag is the case that asks for it.
    let free = (generate_build && tag_reachable).then(|| {
        quote! {
            /// The module-path door the `view!` lowering calls when this leaf is a tag.
            pub fn build() -> #name {
                #name::build()
            }
        }
    });

    Ok(quote! {
        #free
        impl #name {
            #build
            #(#parsers)*
            #(#setters)*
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
