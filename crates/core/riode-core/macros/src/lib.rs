// Responsibility: Generates component scopes and typed component prop builders.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

mod component_axes;
mod engine;
mod template;
mod runtime_path;
mod scope_args;

use component_axes::axes_tokens;
use engine::fmt as fmt_engine;
use scope_args::{parse_scope_arg, ScopeArgs};

/// Formats a template string with reactive holes, producing a computed value.
#[proc_macro]
pub fn use_format(input: TokenStream) -> TokenStream {
    match runtime_path::resolve() {
        Ok(runtime) => fmt_engine::format_impl_entry(input, runtime),
        Err(err) => err.to_compile_error().into(),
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

fn strip_prop_attrs(sig: &mut syn::Signature) {
    for input in &mut sig.inputs {
        if let syn::FnArg::Typed(pat_type) = input {
            pat_type
                .attrs
                .retain(|attr| !matches!(attr.path(), p if p.is_ident("prop") || p.is_ident("expand") || p.is_ident("grammar")));
        }
    }
}


/// The implicit trailing parameters every component body receives (T5.8
/// step 4, T5.9): the call-site conditional bag, then the axes mask handle.
/// An own argument wearing one of the implicit names is a named compile
/// error — the name belongs to the threading.
fn thread_implicit_params(
    input: &ItemFn,
    clean_sig: &mut syn::Signature,
    runtime: &TokenStream2,
    threads_when: bool,
    declares_axes: bool,
) -> syn::Result<()> {
    let own = |sig: &syn::Signature, name: &str| {
        sig.inputs.iter().any(
            |i| matches!(i, syn::FnArg::Typed(pt) if matches!(&*pt.pat, syn::Pat::Ident(p) if p.ident == name)),
        )
    };
    if threads_when {
        if own(clean_sig, "props_when") {
            return Err(syn::Error::new_spanned(
                &input.sig.ident,
                "#[component] threads an implicit `props_when` parameter; rename the component's own argument",
            ));
        }
        let param: syn::FnArg = syn::parse_quote!(props_when: #runtime::dsl::PropsWhen);
        clean_sig.inputs.push(param);
    }
    if declares_axes {
        if own(clean_sig, "axes") {
            return Err(syn::Error::new_spanned(
                &input.sig.ident,
                "#[component(axes(...))] threads an implicit `axes` parameter; rename the component's own argument",
            ));
        }
        let param: syn::FnArg = syn::parse_quote!(axes: #runtime::dsl::axis::Axes);
        clean_sig.inputs.push(param);
    }
    Ok(())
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
    let runtime = runtime_path::resolve()?;

    let mut clean_sig = sig.clone();
    strip_prop_attrs(&mut clean_sig);
    // T6.7: `#[axe]` arguments declare vocabulary and then vanish — the body
    // reads axes through the mask, never as a frozen value.
    clean_sig.inputs = clean_sig
        .inputs
        .clone()
        .into_iter()
        .filter(|i| !matches!(i, syn::FnArg::Typed(pt) if pt.attrs.iter().any(|a| a.path().is_ident("axe"))))
        .collect();

    // T5.8 step 4 + T5.9: the wrapper threads the implicit trailing
    // parameters every body receives — the call-site conditional bag
    // (`props_when`), then the axes mask handle (`axes`) — so the body can
    // hand both to its box (`<g when=props_when axes=axes>`) and a
    // caller's `if @axis { prop=value }` re-resolves at runtime on the
    // shared mask.
    let threads_when = args.path.is_none();
    let axe = engine::props::axe_names(&input);
    let declares_axes = !axe.is_empty();
    thread_implicit_params(&input, &mut clean_sig, &runtime, threads_when, declares_axes)?;

    let mut body_sig = clean_sig.clone();
    body_sig.ident = body_name.clone();
    // The body is emitted without a visibility, so it stays module-private however
    // the component is declared: the wrapper is the API, and the body would
    // otherwise be a way to run a component's hooks outside a `component_scope`
    // (`roadmap/audit.md` M2). `body_sig` is a `Signature` and carries no
    // visibility at all — `#body_fn` below is `#body_sig #block`, nothing more.
    let body_fn: ItemFn = syn::parse2(quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #(#attrs)*
        #body_sig #block
    })?;

    let mut call_args = arg_names.clone();
    if threads_when {
        call_args.push(quote! { props_when });
    }
    if declares_axes {
        call_args.push(quote! { axes });
    }
    let custom_scope = args.path.is_some();
    let (props_surface, manifest) = published_props(&input, &runtime, declares_axes, custom_scope)?;
    let mut wrapper_sig = clean_sig.clone();
    let scope_call = if let Some(path) = args.path {
        wrapper_sig.output = syn::parse_quote!(-> impl IntoElement);
        quote! { #path(|| #body_name(#(#arg_names),*)) }
    } else {
        wrapper_sig.output = syn::parse_quote!(-> #runtime::__contract::Element);
        let identity = match args.name {
            Some(n) => quote! { #n },
            None => quote! { ::std::concat!(::std::file!(), "::", ::std::stringify!(#name)) },
        };
        quote! { #runtime::__contract::component_scope_named(
            #identity,
            ::std::file!(),
            #manifest,
            || #body_name(#(#call_args),*),
        ) }
    };

    let wrapper = quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #(#attrs)*
        #vis #wrapper_sig #where_clause {
            #scope_call
        }
    };

    let props_tokens = match custom_scope {
        true => quote! {},
        false => props_surface.unwrap_or_else(|| quote! {}),
    };

    let axes_tokens = axes_tokens(&name, &axe, &runtime);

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
                    #vis fn build(#inputs) -> #runtime::__contract::Element {
                    #name(#(#call_args),*)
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

/// The props surface a component publishes, and the manifest the wrapper names.
///
/// Both are expanded before the wrapper because the wrapper's scope call takes the manifest: a
/// component that publishes arguments publishes them at its own boundary, so a reader asks the node
/// what it is instead of consulting a name → manifest table. A custom-scope or generic component
/// publishes nothing and hands over the empty slice.
fn published_props(
    input: &ItemFn,
    runtime: &proc_macro2::TokenStream,
    declares_axes: bool,
    custom_scope: bool,
) -> syn::Result<(Option<proc_macro2::TokenStream>, proc_macro2::TokenStream)> {
    let surface = match custom_scope {
        true => None,
        false => engine::props::expand_props(input, runtime, declares_axes)?,
    };
    let manifest = match (&surface, input.sig.generics.params.is_empty()) {
        (Some(_), true) => {
            let props_ty = engine::props::props_type(&input.sig.ident);
            quote! { #props_ty::MANIFEST }
        }
        _ => quote! { &[] },
    };
    Ok((surface, manifest))
}

fn call_arg_names(input: &ItemFn) -> Vec<proc_macro2::TokenStream> {
    // T6.7: `#[axe]` arguments are vocabulary, not values — no generated
    // call passes them; the axes travel through the mask handle instead.
    input
        .sig
        .inputs
        .iter()
        .filter(|arg| {
            !matches!(arg, syn::FnArg::Typed(pt) if pt.attrs.iter().any(|a| a.path().is_ident("axe")))
        })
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
