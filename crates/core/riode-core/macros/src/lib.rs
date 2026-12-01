// Responsibility: Generates component scopes and typed component prop builders.

use proc_macro::TokenStream;
use quote::quote;
use syn::parse::Parser;
use syn::{parse_macro_input, ItemFn};

mod engine;
mod runtime_path;

use engine::fmt as fmt_engine;

/// Formats a template string with reactive holes, producing a computed value.
#[proc_macro]
pub fn use_format(input: TokenStream) -> TokenStream {
    fmt_engine::format_impl_entry(input, runtime_path::resolve())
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

#[derive(Default)]
struct ScopeArgs {
    path: Option<syn::Path>,
    name: Option<syn::LitStr>,
    /// T5.7: the marker props a caller may paint onto the component —
    /// `paint(fill, shadow)`. The listed idents resolve in the component's
    /// scope (`use riode_primitives::props::fill;`), exactly like `view!`.
    paint: Vec<syn::Ident>,
    /// T5.8: the axis states the component's tag offers —
    /// `axes(hovered, pressed)`. Each name must be an engine axis; the
    /// declaration order is the bit order.
    axes: Vec<syn::Ident>,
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
                } else if ident == "paint" {
                    let list;
                    syn::parenthesized!(list in input);
                    while !list.is_empty() {
                        out.paint.push(list.parse::<syn::Ident>()?);
                        if !list.is_empty() {
                            list.parse::<syn::Token![,]>()?;
                        }
                    }
                    if out.paint.is_empty() {
                        return Err(syn::Error::new_spanned(
                            ident,
                            "paint(...) lists at least one marker prop",
                        ));
                    }
                } else {
                    return Err(syn::Error::new_spanned(
                        ident,
                        "unknown option, expected `name = ...`, `scope = ...`, `paint(...)`, or `axes(...)`",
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
    let runtime = runtime_path::resolve();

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
        wrapper_sig.output = syn::parse_quote!(-> #runtime::internal::Element);
        let identity = match args.name {
            Some(n) => quote! { #n },
            None => quote! { ::std::concat!(::std::file!(), "::", ::std::stringify!(#name)) },
        };
        quote! { #runtime::internal::component_scope_named(#identity, ::std::file!(), || #body_name(#(#arg_names),*)) }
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
        engine::props::expand_props(&input, &runtime, &args.paint)?.unwrap_or_else(|| quote! {})
    };

    let axes_tokens = axes_tokens(&name, &args.axes, &runtime);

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
                    #vis fn build(#inputs) -> #runtime::internal::Element {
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
        #axes_tokens
    })
}

/// T5.8: the axis declaration — `#[component(axes(hovered, pressed))]`
/// generates the `AXES` export and the `HasAxes` impl from one declaration,
/// with the engine axis vocabulary as the only legal names. Declaration
/// order is the bit order; a duplicated name is a compile error.
fn axes_tokens(
    name: &syn::Ident,
    axes: &[syn::Ident],
    runtime: &proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    if axes.is_empty() {
        return quote! {};
    }
    let mut seen: Vec<String> = Vec::new();
    let specs: Vec<proc_macro2::TokenStream> = axes
        .iter()
        .map(|axis| {
            let spec = match axis.to_string().as_str() {
                "hovered" => quote! { #runtime::dsl::axis::HOVERED },
                "pressed" => quote! { #runtime::dsl::axis::PRESSED },
                "focused" => quote! { #runtime::dsl::axis::FOCUSED },
                "disabled" => quote! { #runtime::dsl::axis::DISABLED },
                "selected" => quote! { #runtime::dsl::axis::SELECTED },
                other => {
                    return syn::Error::new_spanned(
                        axis,
                        format!(
                            "unknown axis `{other}`; the engine vocabulary is hovered, pressed, focused, disabled, selected"
                        ),
                    )
                    .to_compile_error()
                }
            };
            let key = axis.to_string();
            if seen.contains(&key) {
                return syn::Error::new_spanned(axis, format!("axis `{}` is declared twice", axis))
                    .to_compile_error();
            }
            seen.push(key);
            spec
        })
        .collect();
    quote! {
        #[doc = "The axis states this component's tag offers — `if @name` may test these."]
        impl #name {
            pub const AXES: &'static [#runtime::dsl::AxisSpec] = &[ #(#specs),* ];
        }

        impl #runtime::dsl::HasAxes for #name {
            const AXES: &'static [#runtime::dsl::AxisSpec] = Self::AXES;
        }
    }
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
