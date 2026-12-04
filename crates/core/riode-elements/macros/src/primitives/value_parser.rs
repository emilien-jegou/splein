// Responsibility: Exposes the generic property literal grammar engine.

mod color;
mod composite;
mod expand;
mod filter;
mod gap;
mod gradient;
mod grid;
mod geometry;
mod mask_expr;
mod grammar;
mod paint;
mod layout;
mod model;
mod numeric;
mod paint_syntax;
mod scalar;
mod shadow;

pub(crate) fn expand(input: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    expand::expand(input)
}
