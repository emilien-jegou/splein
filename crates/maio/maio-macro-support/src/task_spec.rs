// Responsibility: The `TaskSpec` derive body, binding a task struct to its journal kind and revision.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, LitInt, LitStr};

/// Expand `#[derive(TaskSpec)] #[task(kind = "image:rasterize", version = 1)]`.
///
/// The kind string and the revision are the two facts the journal and the
/// artifact header need, and they must match between the macro that registers a
/// task and the processor that bakes it. Deriving them from one declaration is
/// how that stops being a convention. `version` defaults to 1.
pub fn expand_task_spec(input: DeriveInput) -> syn::Result<TokenStream2> {
    let attribute = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("task"))
        .ok_or_else(|| {
            syn::Error::new_spanned(
                &input.ident,
                "TaskSpec needs `#[task(kind = \"...\")]` to name its journal kind",
            )
        })?;

    let mut kind: Option<LitStr> = None;
    let mut version: Option<LitInt> = None;
    attribute.parse_nested_meta(|meta| {
        if meta.path.is_ident("kind") {
            kind = Some(meta.value()?.parse()?);
            return Ok(());
        }
        if meta.path.is_ident("version") {
            version = Some(meta.value()?.parse()?);
            return Ok(());
        }
        Err(meta.error("unknown `task` option: expected `kind` or `version`"))
    })?;

    let kind = kind.ok_or_else(|| syn::Error::new_spanned(attribute, "`#[task(kind = ...)]` is required"))?;
    let version = match version {
        Some(lit) => quote! { #lit },
        None => quote! { 1 },
    };

    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    Ok(quote! {
        impl #impl_generics ::maio_core::TaskSpec for #ident #ty_generics #where_clause {
            const KIND: &'static str = #kind;
            const VERSION: u32 = #version;
        }
    })
}
