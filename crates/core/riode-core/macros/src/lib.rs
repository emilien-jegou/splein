// Responsibility: Generates component scopes and typed component prop builders.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse_macro_input, ItemFn, Type};

mod axes_group;
mod component_axes;
mod engine;
mod expose;
mod template;
mod runtime_path;
mod scope_args;

use axes_group::expand_axes_group;
use component_axes::axes_tokens;
use expose::{expand as expand_expose, Expose};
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

/// Publishes one of a component's declared axes from the state the body keeps.
///
/// ```ignore
/// #[axes] struct PanelAxes { open: bool }
///
/// #[component]
/// fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
///     let open = use_signal(false);
///     expose!(open = open);
///     view! { <g @=axes><Button on:click={move |_| open.toggle()}>"x"</Button></g> }
/// }
/// ```
///
/// The source is read lazily, so a caller's `if @open` asks the signal when the prop resolves. It
/// needs a `#[axe(group)]` argument, because that is what puts the instance's handle in scope.
#[proc_macro]
pub fn expose(input: TokenStream) -> TokenStream {
    let parsed = parse_macro_input!(input as Expose);
    match runtime_path::resolve() {
        Ok(runtime) => expand_expose(parsed, &runtime).into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Declares a component's axis interface: the names it publishes, as one type.
///
/// `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }` generates the type, its specs (in
/// declaration order, which is the bit order) and the trait impls a component tag and a `@=axes`
/// splat need. The fields are vocabulary, not storage.
#[proc_macro_attribute]
pub fn axes(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let attr: TokenStream2 = attr.into();
        return syn::Error::new_spanned(attr, "`#[axes]` takes no arguments")
            .to_compile_error()
            .into();
    }
    let input = parse_macro_input!(item as syn::DeriveInput);
    let runtime = match runtime_path::resolve() {
        Ok(runtime) => runtime,
        Err(err) => return err.to_compile_error().into(),
    };
    match expand_axes_group(input, &runtime) {
        Ok(tokens) => tokens.into(),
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
    group: Option<(&syn::Ident, &Type)>,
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
    if let Some((ident, ty)) = group {
        let name = ident.to_string();
        if own(clean_sig, &name) {
            return Err(syn::Error::new_spanned(
                &input.sig.ident,
                format!(
                    "#[component] threads the `#[axe(group)]` argument as an implicit `{name}` \
                     parameter; rename the component's own argument"
                ),
            ));
        }
        let param: syn::FnArg = syn::parse_quote!(#ident: #ty);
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
    // T6.7: the `#[axe(group)]` argument is threaded by the wrapper (see
    // `thread_implicit_params`), never taken from the call site, so the
    // declaration leaves the signature the author wrote.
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
    let group = engine::props::axes_group(&input)?;
    let group_refs = group
        .as_ref()
        .map(|(ident, ty)| (ident, ty));
    thread_implicit_params(&input, &mut clean_sig, &runtime, threads_when, group_refs)?;

    // The `#[axe(group)]` argument stays the body's own to splat; the *handle* behind it is what
    // `expose!` publishes through, so it is put in scope here rather than spelled by every body.
    // The name is double-underscored and never advertised: a body that reads it is doing something
    // the DSL does not offer.
    let mut body_block = block.clone();
    if let Some((ident, ty)) = &group {
        let inject: syn::Stmt = syn::parse_quote! {
            let __riode_axes: #runtime::dsl::axis::Axes =
                <#ty as #runtime::dsl::axis::AxesGroup>::handle(&#ident);
        };
        body_block.stmts.insert(0, inject);
    }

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
        #body_sig #body_block
    })?;

    let mut call_args = arg_names.clone();
    if threads_when {
        call_args.push(quote! { props_when });
    }
    if let Some((ident, _)) = &group {
        call_args.push(quote! { #ident });
    }
    let custom_scope = args.path.is_some();
    let (props_surface, manifest) = published_props(&input, &runtime, group_refs, custom_scope)?;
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

    let axes_tokens = axes_tokens(&name, group_refs, &runtime);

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
    group: Option<(&syn::Ident, &Type)>,
    custom_scope: bool,
) -> syn::Result<(Option<proc_macro2::TokenStream>, proc_macro2::TokenStream)> {
    let surface = match custom_scope {
        true => None,
        false => engine::props::expand_props(input, runtime, group)?,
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
    // T6.7: the group argument is a value the wrapper threads, not a
    // call-site prop, so no generated call reads it from the props record.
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
