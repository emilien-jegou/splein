// Responsibility: `#[component]`'s expansion — the body function, the wrapper that scopes it, the
// props record it publishes, and the deferred element a `#[context]` declaration needs.

use quote::quote;
use syn::{ItemFn, Type};

use crate::component_axes::axes_tokens;
use crate::scope_args::ScopeArgs;

pub(crate) fn strip_prop_attrs(sig: &mut syn::Signature) {
    for input in &mut sig.inputs {
        if let syn::FnArg::Typed(pat_type) = input {
            pat_type.attrs.retain(|attr| {
                !matches!(attr.path(), p if p.is_ident("prop")
                        || p.is_ident("expand")
                        || p.is_ident("grammar")
                        || p.is_ident("context"))
            });
        }
    }
}

use crate::context_args::{context_args, deferred_build, resolve_context_args, DeferredBuild};

/// The implicit trailing parameters every component body receives (T5.8
/// step 4, T5.9): the call-site conditional bag, then the axes mask handle.
/// An own argument wearing one of the implicit names is a named compile
/// error — the name belongs to the threading.
fn thread_implicit_params(
    input: &ItemFn,
    clean_sig: &mut syn::Signature,
    group: Option<(&syn::Ident, &Type)>,
) -> syn::Result<()> {
    let own = |sig: &syn::Signature, name: &str| {
        sig.inputs.iter().any(
            |i| matches!(i, syn::FnArg::Typed(pt) if matches!(&*pt.pat, syn::Pat::Ident(p) if p.ident == name)),
        )
    };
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

pub(crate) fn expand_component(
    input: ItemFn,
    args: ScopeArgs,
) -> syn::Result<proc_macro2::TokenStream> {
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
    let runtime = crate::runtime_path::resolve()?;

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

    // T5.8 step 4: the wrapper threads the axes mask handle (`axes`) every body receives, so a
    // caller's `if @axis { prop=value }` re-resolves at runtime on the shared mask.
    let group = crate::engine::props::axes_group(&input)?;
    let group_refs = group.as_ref().map(|(ident, ty)| (ident, ty));
    thread_implicit_params(&input, &mut clean_sig, group_refs)?;

    // A `#[context]` argument is not a prop: the provider above supplies it and the call site
    // cannot. `#[component]` therefore resolves it in two places, and the difference is the point of
    // the annotation — the wrapper resolves it when the body is called (a direct Rust call is a
    // claim that the value is there), while the props builder's `build()` hands back an element
    // whose body runs at reconcile, where the ancestor chain is live, and which renders nothing plus
    // one console line when a required channel is absent.
    // Read from the declaration, not from `clean_sig`: `strip_prop_attrs` has already removed the
    // marker, because an expansion must not emit an attribute that does not exist.
    let contexts = context_args(&input.sig)?;
    if !contexts.is_empty() && args.path.is_some() {
        return Err(syn::Error::new_spanned(
            &input.sig.ident,
            "`#[context]` and a custom scope are two answers to the same question; pick one",
        ));
    }
    let resolution = resolve_context_args(&contexts, &clean_sig, &runtime);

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

    let call_args = resolution.call_args;
    let wrapper_lets = resolution.resolved;
    let deferred_lets = resolution.deferred;
    let custom_scope = args.path.is_some();
    let deferred = !contexts.is_empty();
    let identity = match args.name {
        Some(n) => quote! { #n },
        None => quote! { ::std::concat!(::std::file!(), "::", ::std::stringify!(#name)) },
    };
    // The props record and the wrapper both speak to the call site, and a `#[context]` argument is
    // not the call site's to supply: it leaves the signature here, so the builder cannot offer it and
    // the tag cannot pass it.
    let keeps_argument = |arg: &syn::FnArg| {
        !matches!(arg, syn::FnArg::Typed(pt)
            if matches!(&*pt.pat, syn::Pat::Ident(p)
                if contexts.iter().any(|c| c.ident == p.ident)))
    };
    let mut props_input = input.clone();
    props_input.sig.inputs = input
        .sig
        .inputs
        .iter()
        .filter(|a| keeps_argument(a))
        .cloned()
        .collect();
    let (props_surface, manifest) =
        published_props(&props_input, &runtime, group_refs, custom_scope, deferred)?;
    let mut wrapper_sig = clean_sig.clone();
    wrapper_sig.inputs = wrapper_sig
        .inputs
        .iter()
        .filter(|a| keeps_argument(a))
        .cloned()
        .collect();
    let scope_call = if let Some(path) = args.path {
        wrapper_sig.output = syn::parse_quote!(-> impl IntoElement);
        quote! { #path(|| #body_name(#(#arg_names),*)) }
    } else {
        wrapper_sig.output = syn::parse_quote!(-> #runtime::__contract::Element);
        quote! {
            #runtime::__contract::component_scope_named()
                .path(#identity)
                .source_file(::std::file!())
                .manifest(#manifest)
                .body(|| #body_name(#(#call_args),*))
                .call()
        }
    };

    let wrapper = quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #(#attrs)*
        #vis #wrapper_sig #where_clause {
            #(#wrapper_lets)*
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
    } else if deferred {
        deferred_build(&DeferredBuild {
            name: &name,
            vis,
            inputs: &wrapper_sig.inputs,
            runtime: &runtime,
            identity: &identity,
            manifest: &manifest,
            body_name: &body_name,
            call_args: &call_args,
            lets: &deferred_lets,
        })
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
    deferred: bool,
) -> syn::Result<(Option<proc_macro2::TokenStream>, proc_macro2::TokenStream)> {
    let surface = match custom_scope {
        true => None,
        false => crate::engine::props::expand_props(input, runtime, group, deferred)?,
    };
    let manifest = match (&surface, input.sig.generics.params.is_empty()) {
        (Some(_), true) => {
            let props_ty = crate::engine::props::props_type(&input.sig.ident);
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
