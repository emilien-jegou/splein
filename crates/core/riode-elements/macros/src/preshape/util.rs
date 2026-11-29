// Responsibility: Engine-side token construction for placeholder and inline image sources.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Tokens a bake hands back to the caller's expression position.
pub(crate) struct BakedAsset {
    pub tokens: TokenStream2,
}

/// A zero-filled source of the requested size.
///
/// Emitted when a source is missing or unreadable: the build warns and keeps
/// going, and the frame draws an empty texture instead of failing to compile.
pub(crate) fn empty_image_source(w: u32, h: u32) -> TokenStream2 {
    let zeros = vec![0u8; (w.saturating_mul(h).saturating_mul(4)) as usize];
    let lit = syn::LitByteStr::new(&zeros, proc_macro2::Span::call_site());
    quote!(::riode::scene::ImageSource::from_static_rgba8(#w, #h, #lit))
}

pub(crate) fn bytes_literal(bytes: &[u8]) -> TokenStream2 {
    let lit = syn::LitByteStr::new(bytes, proc_macro2::Span::call_site());
    quote!(#lit)
}
