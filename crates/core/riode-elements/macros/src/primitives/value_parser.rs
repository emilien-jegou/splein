// Responsibility: Exposes the generic property literal grammar engine.

mod color;
mod composite;
mod expand;
mod grammar;
mod layout;
mod model;
mod numeric;
mod scalar;

pub(crate) fn expand(input: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    expand::expand(input)
}
