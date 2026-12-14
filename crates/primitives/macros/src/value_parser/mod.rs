// Responsibility: Exposes the generic property literal grammar engine.

mod imports {
    pub(super) use proc_macro2::{Group, Span, TokenStream as TokenStream2, TokenTree};
    pub(super) use quote::quote;
    pub(super) use syn::LitStr;

    /// The crate's one brace scanner, which the holes split and `view!`'s text interpolation share.
    pub(super) use riode_macro_support::holes;
}

mod box_tuple;
mod color;
mod composite;
mod drag;
mod expand;
mod filter;
mod gap;
mod gradient;
mod geometry;
mod holes;
mod mask_expr;
mod grammar;
mod paint;
mod layout;
mod model;
mod numeric;
mod pair;
mod paint_syntax;
mod phases;
mod scalar;
mod shadow;
mod timeline;
mod track;
mod transition;

/// The unit model at the attribute: one rule, and the doors that apply it. Declared here rather than
/// beside one parser because it reads three of them — a size, a scalar length and a painted length —
/// and the claim is that they agree.
#[cfg(test)]
#[path = "units_tests.rs"]
mod units_tests;

pub(crate) fn expand(input: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    expand::expand(input)
}

/// The `filter` grammar as a value: `filter!("grayscale, saturate 0.5")` lowers
/// to the `ColorMatrix` the attribute lowers to. The property name only shapes
/// the error text, so it reads `filter`.
///
/// This is the same parser as the attribute, not a second one — a call-site
/// macro that re-implemented it would be the drift this crate exists to remove.
pub(crate) fn filter_value(input: &syn::LitStr) -> syn::Result<proc_macro2::TokenStream> {
    filter::parse_filter(&syn::LitStr::new("filter", input.span()), input)
}

/// The glyph-shadow grammar as a value: `glyph_shadow!("0pt 2pt 4pt #00000066")` lowers
/// to the run's `GlyphShadow` — the string half of the box `shadow=`, published
/// so a theme can spell it without a constructor chain.
pub(crate) fn text_shadow_value(input: &syn::LitStr) -> syn::Result<proc_macro2::TokenStream> {
    let base = quote::quote! { ::riode::scene::glyph_shadow::GlyphShadow };
    shadow::parse_shadow(
        &syn::LitStr::new("glyph_shadow", input.span()),
        input,
        base,
        // The glyph shadow is built from parsed ops at expansion; it has no run-time parser to
        // re-reach, so a hole is refused rather than lowered into something that cannot work.
        None,
    )
}
