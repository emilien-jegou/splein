// Single responsibility: Procedural macro entry points exposing Riode's declarative RSX and component model.
// Engine-side only: `view!`, `#[component]`. Build-time asset baking lives in `riode-elements-macros`.

#![feature(proc_macro_diagnostic)]

use proc_macro::TokenStream;
use quote::quote;
use syn::parse::Parser;
use syn::{parse_macro_input, DeriveInput, ItemFn};

mod engine;
mod primitives {
    pub mod attr;
}

/// RSX over the builder DSL: `<g w="fill">…</g>`.
#[proc_macro]
pub fn view(tokens: TokenStream) -> TokenStream {
    match engine::view_expand(tokens.into()) {
        Ok(t) => t.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Marks a function as a component with reactive hook scope and typed props builder.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = match parse_scope_arg(attr) {
        Ok(args) => args,
        Err(err) => return err.to_compile_error().into(),
    };

    let input = parse_macro_input!(item as ItemFn);
    match expand_component(input, args) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derives the marker type and constructor contract for a named group prop.
///
/// `#[prop(name = fill, order = 100, ctor = solid, args = u32)]`
#[proc_macro_derive(ViewProps, attributes(prop))]
pub fn view_props(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand_view_props(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_view_props(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    use quote::format_ident;
    use syn::{LitInt, Path, Type};

    let mut name = None;
    let mut order = None;
    let mut ctor: Option<Path> = None;
    let mut args: Option<Type> = None;
    let mut exclusive = None;
    for attr in &input.attrs {
        if !attr.path().is_ident("prop") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                if name.is_some() {
                    return Err(meta.error("`name` may only be specified once"));
                }
                name = Some(meta.value()?.parse::<syn::Ident>()?);
            } else if meta.path.is_ident("order") {
                if order.is_some() {
                    return Err(meta.error("`order` may only be specified once"));
                }
                order = Some(meta.value()?.parse::<LitInt>()?);
            } else if meta.path.is_ident("ctor") {
                if ctor.is_some() {
                    return Err(meta.error("`ctor` may only be specified once"));
                }
                ctor = Some(meta.value()?.parse::<Path>()?);
            } else if meta.path.is_ident("args") {
                if args.is_some() {
                    return Err(meta.error("`args` may only be specified once"));
                }
                args = Some(meta.value()?.parse::<Type>()?);
            } else if meta.path.is_ident("exclusive") {
                if exclusive.is_some() {
                    return Err(meta.error("`exclusive` may only be specified once"));
                }
                exclusive = Some(meta.value()?.parse::<syn::LitStr>()?);
            } else {
                return Err(meta.error(
                    "unsupported prop option; expected name, order, ctor, args, or exclusive",
                ));
            }
            Ok(())
        })?;
    }

    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "ViewProps cannot be derived for generic value types",
        ));
    }
    let name = name.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(name = ...)]`")
    })?;
    let prop_name = name.to_string();
    if !is_prop_ident(&prop_name) {
        return Err(syn::Error::new_spanned(
            &name,
            "prop names must be snake_case Rust identifiers",
        ));
    }
    if is_reserved_prop_name(&prop_name) {
        return Err(syn::Error::new_spanned(
            &name,
            format!("`{prop_name}` is reserved for a built-in group property"),
        ));
    }
    let order = order.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(order = ...)]`")
    })?;
    let order = order.base10_parse::<u32>().map_err(|_| {
        syn::Error::new_spanned(
            &order,
            "`order` must be an integer in the range 0..=u32::MAX",
        )
    })?;
    let ctor = ctor.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(ctor = ...)]`")
    })?;
    let args = args.ok_or_else(|| {
        syn::Error::new_spanned(
            &input.ident,
            "ViewProps requires `#[prop(args = Type)]`; constructor signatures are not visible to derive macros",
        )
    })?;
    let value = input.ident;
    let marker = format_ident!("{}", name);
    let visibility = input.vis;
    let exclusive = match exclusive {
        Some(group) if group.value().trim().is_empty() => {
            return Err(syn::Error::new_spanned(
                group,
                "`exclusive` group names must not be empty",
            ));
        }
        Some(group) => quote! { Some(#group) },
        None => quote! { None },
    };

    let ctor_args = match &args {
        Type::Tuple(tuple) => {
            let names = (0..tuple.elems.len())
                .map(|i| format_ident!("arg_{i}"))
                .collect::<Vec<_>>();
            let call = quote! { #value::#ctor(#(#names),*) };
            quote! {
                let (#(#names,)*) = args;
                #call
            }
        }
        _ => quote! { #value::#ctor(args) },
    };
    Ok(quote! {
        #[allow(non_camel_case_types)]
        #visibility struct #marker;

        impl ::riode::dsl::GroupViewProp for #marker {
            const NAME: &'static str = stringify!(#marker);
            const ORDER: u32 = #order;
            const EXCLUSIVE: Option<&'static str> = #exclusive;
            type Args = #args;
            type Value = #value;

            fn build(args: Self::Args) -> Self::Value {
                #ctor_args
            }
        }
    })
}

fn is_prop_ident(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_reserved_prop_name(name: &str) -> bool {
    crate::engine::generic::is_group_builtin(name) || name == "opacity"
}

#[cfg(test)]
mod view_props_tests {
    use super::expand_view_props;
    use syn::DeriveInput;

    fn expand(input: DeriveInput) -> Result<proc_macro2::TokenStream, String> {
        expand_view_props(input).map_err(|error| error.to_string())
    }

    #[test]
    fn duplicate_options_are_rejected_at_the_prop_attribute() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 10, order = 20, ctor = new, args = u32)]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`order` may only be specified once"));
    }

    #[test]
    fn out_of_range_order_has_a_direct_diagnostic() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 4294967296, ctor = new, args = u32)]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`order` must be an integer"));
    }

    #[test]
    fn empty_exclusive_group_is_rejected() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 10, ctor = new, args = u32, exclusive = "  ")]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`exclusive` group names must not be empty"));
    }
}

#[derive(Default)]
struct ScopeArgs {
    path: Option<syn::Path>,
    name: Option<syn::LitStr>,
}

fn parse_scope_arg(attr: TokenStream) -> syn::Result<ScopeArgs> {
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

fn strip_prop_attrs(sig: &mut syn::Signature) {
    for input in &mut sig.inputs {
        if let syn::FnArg::Typed(pat_type) = input {
            pat_type.attrs.retain(|attr| !attr.path().is_ident("prop"));
        }
    }
}

fn expand_component(input: ItemFn, args: ScopeArgs) -> syn::Result<proc_macro2::TokenStream> {
    if input.sig.asyncness.is_some() {
        return Err(syn::Error::new_spanned(
            input.sig.asyncness,
            "#[component] cannot be async",
        ));
    }

    let name = input.sig.ident.clone();
    let body_name = syn::Ident::new(&format!("__riode_component_body_{name}"), name.span());
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let where_clause = &input.sig.generics.where_clause;
    let arg_names = call_arg_names(&input);

    let mut clean_sig = sig.clone();
    strip_prop_attrs(&mut clean_sig);

    let mut body_sig = clean_sig.clone();
    body_sig.ident = body_name.clone();
    let body_fn: ItemFn = syn::parse2(quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #(#attrs)*
        #body_sig #block
    })?;

    let custom_scope = args.path.is_some();
    let mut wrapper_sig = clean_sig.clone();
    let scope_call = if let Some(path) = args.path {
        wrapper_sig.output = syn::parse_quote!(-> impl IntoElement);
        quote! { #path(|| #body_name(#(#arg_names),*)) }
    } else {
        wrapper_sig.output = syn::parse_quote!(-> ::riode::internal::Element);
        let identity = match args.name {
            Some(n) => quote! { #n },
            None => quote! { ::std::concat!(::std::file!(), "::", ::std::stringify!(#name)) },
        };
        quote! { ::riode::internal::component_scope_named(#identity, ::std::file!(), || #body_name(#(#arg_names),*)) }
    };

    let wrapper = quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #(#attrs)*
        #vis #wrapper_sig #where_clause {
            #scope_call
        }
    };

    let props_tokens = if custom_scope {
        quote! {}
    } else {
        engine::props::expand_props(&input)?.unwrap_or_else(|| quote! {})
    };

    let build_tokens = if custom_scope || !input.sig.generics.params.is_empty() {
        quote! {}
    } else {
        let inputs = &clean_sig.inputs;
        quote! {
            #[doc(hidden)]
            #[allow(non_snake_case)]
            #[allow(dead_code)]
            #vis struct #name { _riode_build: () }

            impl #name {
                #[allow(clippy::too_many_arguments)]
                #vis fn build(#inputs) -> ::riode::internal::Element {
                    #name(#(#arg_names),*)
                }
            }
        }
    };

    Ok(quote! {
        #body_fn
        #wrapper
        #props_tokens
        #build_tokens
    })
}

fn call_arg_names(input: &ItemFn) -> Vec<proc_macro2::TokenStream> {
    input
        .sig
        .inputs
        .iter()
        .map(|arg| match arg {
            syn::FnArg::Typed(pat) => match &*pat.pat {
                syn::Pat::Ident(ident) => {
                    let n = &ident.ident;
                    quote! { #n }
                }
                _ => quote! { _ },
            },
            syn::FnArg::Receiver(_) => quote! { _self },
        })
        .collect()
}
