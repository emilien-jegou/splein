// Responsibility: Lower a `#[context]` argument into the reads a component's wrapper performs, the
// ones its deferred thunk performs, and the argument list its body is called with.

use quote::quote;
use syn::Type;

/// One `#[context]` argument: a channel the component declares it needs, supplied by the provider
/// above rather than by the call site (`adversarial-verification.md`, A11).
pub(crate) struct ContextArg {
    pub(crate) ident: syn::Ident,
    /// The channel's payload type. `Option<T>` is stripped, because the payload is the key: an
    /// optional declaration addresses the same channel a required one does.
    payload: Type,
    optional: bool,
    /// The local the resolved value is bound to, in the wrapper and in the deferred thunk.
    local: syn::Ident,
}

pub(crate) fn context_args(sig: &syn::Signature) -> syn::Result<Vec<ContextArg>> {
    let mut args: Vec<ContextArg> = Vec::new();
    for input in sig.inputs.iter() {
        let syn::FnArg::Typed(pat_type) = input else {
            continue;
        };
        let Some(attr) = pat_type
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("context"))
        else {
            continue;
        };
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            return Err(syn::Error::new_spanned(
                attr,
                "`#[context]` takes no arguments: the argument's type names the channel",
            ));
        }
        let syn::Pat::Ident(pattern) = &*pat_type.pat else {
            return Err(syn::Error::new_spanned(
                &pat_type.pat,
                "`#[context]` needs a plain argument name",
            ));
        };
        let (payload, optional) = match option_payload(&pat_type.ty) {
            Some(inner) => (inner, true),
            None => ((*pat_type.ty).clone(), false),
        };
        let local = syn::Ident::new(&format!("__riode_ctx_{}", args.len()), pattern.ident.span());
        args.push(ContextArg {
            ident: pattern.ident.clone(),
            payload,
            optional,
            local,
        });
    }
    Ok(args)
}

/// `Option<T>`'s `T`, when the type is spelled that way.
pub(crate) fn option_payload(ty: &Type) -> Option<Type> {
    let Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    match args.args.first()? {
        syn::GenericArgument::Type(inner) => Some(inner.clone()),
        _ => None,
    }
}

/// What a `#[context]` declaration expands to: the reads the wrapper performs, the ones the deferred
/// thunk performs, and the argument list the body is called with — in declaration order, so the
/// body's own signature is never reordered.
pub(crate) struct ContextResolution {
    pub(crate) resolved: Vec<proc_macro2::TokenStream>,
    pub(crate) deferred: Vec<proc_macro2::TokenStream>,
    pub(crate) call_args: Vec<proc_macro2::TokenStream>,
}

pub(crate) fn resolve_context_args(
    contexts: &[ContextArg],
    clean_sig: &syn::Signature,
    runtime: &proc_macro2::TokenStream,
) -> ContextResolution {
    // The wrapper resolves what it can panic on (a direct Rust call is a claim that the value is
    // there); the deferred thunk names the absent required channel instead of panicking, and takes
    // an optional one as `None`.
    let resolved = contexts.iter().map(|arg| {
        let (local, payload) = (&arg.local, &arg.payload);
        match arg.optional {
            true => quote! {
                let #local: ::std::option::Option<#payload> =
                    #runtime::reactive::Ctx::<#payload>::new().now();
            },
            false => quote! { let #local = #runtime::reactive::Ctx::<#payload>::new().get_now(); },
        }
    });
    let deferred = contexts.iter().map(|arg| {
        let (local, payload) = (&arg.local, &arg.payload);
        match arg.optional {
            true => quote! {
                let #local: ::std::option::Option<#payload> =
                    #runtime::reactive::Ctx::<#payload>::new().now();
            },
            false => quote! {
                let ::std::option::Option::Some(#local) =
                    #runtime::reactive::Ctx::<#payload>::new().now()
                else {
                    return ::std::result::Result::Err(::std::any::type_name::<#payload>());
                };
            },
        }
    });
    let mut call_args: Vec<proc_macro2::TokenStream> = Vec::new();
    for input in clean_sig.inputs.iter() {
        let syn::FnArg::Typed(pat_type) = input else {
            continue;
        };
        let syn::Pat::Ident(pattern) = &*pat_type.pat else {
            continue;
        };
        call_args.push(
            match contexts.iter().find(|arg| arg.ident == pattern.ident) {
                Some(arg) => {
                    let local = &arg.local;
                    quote! { #local }
                }
                None => {
                    let name = &pattern.ident;
                    quote! { #name }
                }
            },
        );
    }
    ContextResolution {
        resolved: resolved.collect(),
        deferred: deferred.collect(),
        call_args,
    }
}

/// The `build()` a `#[context]` component publishes: it hands the tree an element that runs the body
/// at reconcile, where the ancestor chain is live, and renders nothing — with one console line —
/// when a required channel is absent.
pub(crate) struct DeferredBuild<'a> {
    pub(crate) name: &'a syn::Ident,
    pub(crate) vis: &'a syn::Visibility,
    pub(crate) inputs: &'a syn::punctuated::Punctuated<syn::FnArg, syn::token::Comma>,
    pub(crate) runtime: &'a proc_macro2::TokenStream,
    pub(crate) identity: &'a proc_macro2::TokenStream,
    pub(crate) manifest: &'a proc_macro2::TokenStream,
    pub(crate) body_name: &'a syn::Ident,
    pub(crate) call_args: &'a [proc_macro2::TokenStream],
    pub(crate) lets: &'a [proc_macro2::TokenStream],
}

pub(crate) fn deferred_build(build: &DeferredBuild<'_>) -> proc_macro2::TokenStream {
    let DeferredBuild {
        name,
        vis,
        inputs,
        runtime,
        identity,
        manifest,
        body_name,
        call_args,
        lets,
    } = build;
    quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #[allow(dead_code)]
        #vis struct #name { _riode_build: () }

        impl #name {
            #[allow(clippy::too_many_arguments)]
            #vis fn build(#inputs) -> #runtime::__contract::Element {
                // The body runs at reconcile, where its builder's `Cx` is no longer ambient: the one
                // that built the tag is carried in, so hooks and the panic boundary behave exactly
                // as they do for a body that runs inside its parent.
                let __riode_scope_cx = #runtime::reactive::Cx::expect_current();
                #runtime::__contract::Element::new(
                    #runtime::__contract::ContextualElement::new(
                        #identity,
                        move || {
                            #(#lets)*
                            ::std::result::Result::Ok(
                                #runtime::__contract::component_scope_named_in()
                                    .cx(__riode_scope_cx)
                                    .path(#identity)
                                    .source_file(::std::file!())
                                    .manifest(#manifest)
                                    .body(|| #body_name(#(#call_args),*))
                                    .call(),
                            )
                        },
                    ),
                )
            }
        }
    }
}
