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
/// The source a *missing* asset falls back to.
///
/// Magenta in a debug build and fully transparent in a release one. The typo already costs a
/// rebuild and a compile warning; a box that is completely invisible costs a screenshot review or
/// nothing at all. Magenta is the one colour no design uses by accident, and the guard means a
/// missed placeholder can never ship as a paint.
pub(crate) fn empty_image_source(w: u32, h: u32) -> TokenStream2 {
    let len = (w.saturating_mul(h).saturating_mul(4)) as usize;
    let debug = syn::LitByteStr::new(&vec![0xFFu8; len], proc_macro2::Span::call_site());
    let release = syn::LitByteStr::new(&vec![0u8; len], proc_macro2::Span::call_site());
    quote! {
        ::riode::scene::ImageSource::from_static_rgba8(
            #w,
            #h,
            if cfg!(debug_assertions) { #debug } else { #release },
        )
    }
}

pub(crate) fn bytes_literal(bytes: &[u8]) -> TokenStream2 {
    let lit = syn::LitByteStr::new(bytes, proc_macro2::Span::call_site());
    quote!(#lit)
}
