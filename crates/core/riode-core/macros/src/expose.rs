// Responsibility: The `expose!` macro — a component body publishes a signal as one of its declared axes.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, Token};

/// `expose!(open = is_open)` — the component's `open` axis is whatever `is_open` reads.
///
/// The declaration (`#[axes] struct DropdownAxes { open: bool }`) says the name exists; this says
/// where the value comes from. The source is read lazily, so a caller's `if @open` asks the signal
/// at resolution time and the body does not have to run again.
///
/// The handle is the one `#[component]` puts in scope for a `#[axe(group)]` argument, so a body
/// never spells `axes.handle()` itself.
pub(crate) struct Expose {
    /// The pairs, in written order: each is one `name = source`.
    pairs: Vec<(Ident, Expr)>,
}

impl Parse for Expose {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut pairs = Vec::new();
        while !input.is_empty() {
            let name: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let source: Expr = input.parse()?;
            pairs.push((name, source));
            if input.is_empty() {
                break;
            }
            input.parse::<Token![,]>()?;
        }
        if pairs.is_empty() {
            return Err(syn::Error::new(
                input.span(),
                "`expose!` names at least one axis: `expose!(open = is_open)`",
            ));
        }
        Ok(Self { pairs })
    }
}

/// The expansion: one `publish` per pair.
pub(crate) fn expand(expose: Expose, runtime: &TokenStream2) -> TokenStream2 {
    let publishes = expose.pairs.iter().map(|(name, source)| {
        // Kebab, the same spelling the declaration uses, so `expose!(is_open = …)` publishes
        // `@is-open` exactly like `#[axes] struct … { is_open: bool }` declares it.
        let axis = riode_grammar::spelling::kebab(&name.to_string());
        quote! {
            __riode_axes.publish(#axis, {
                let source = #source;
                move || #runtime::reactive::SignalRead::get(&source)
            });
        }
    });
    quote! { #(#publishes)* }
}
