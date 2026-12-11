// Responsibility: Exports the element-owned asset and RSX proc-macro entry points.

#![feature(proc_macro_diagnostic, proc_macro_tracked_env, proc_macro_tracked_path)]

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod engine;
mod leaf_element;
mod preshape;
mod props_bundle;
mod bundle_apply;
mod bundle_namespace;
mod primitives {
    pub(crate) mod attr;
}

/// RSX over the element builder DSL.
///
/// The property half of the macro surface — the literal grammars, `parse_prop!` and the `ViewProps`
/// marker derive — lives in `riode-prop-macros`, so a crate that only writes paint stages does not
/// compile a view parser. This crate depends on it and keeps what needs `riode-rsx`: the tag lowering, the
/// leaf derive, and the build-time asset macros below.
#[proc_macro]
pub fn view(tokens: TokenStream) -> TokenStream {
    match engine::view_expand(tokens.into()) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Derives common leaf-element builder plumbing and const literal parser entry points.
/// T6.1: a bundle struct owns its attribute surface — one field per
/// attribute, `#[prop(grammar = …)]` naming the string form per field. Generates
/// the bundle's dispatch macro, `gather_into`, and `apply_to`.
///
/// `#[props(default_ns = "on")]` on the struct adds the namespace the
/// record serves: a component taking it with `#[prop(expand)]` is then called as
/// `<Chip on:click={…}>`, resolved against that record's own member list.
#[proc_macro_derive(Props, attributes(prop, grammar, set, props))]
pub fn props_bundle(input: TokenStream) -> TokenStream {
    props_bundle::expand(input)
}

#[proc_macro_derive(LeafElement, attributes(leaf_element, prop))]
pub fn leaf_element(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match leaf_element::expand(input) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Build-time SVG rasterization: `include_svg!("icon.svg", 64, 64)`.
#[proc_macro]
pub fn include_svg(tokens: TokenStream) -> TokenStream {
    match preshape::include_svg_impl(tokens) {
        Ok(t) => riode_macro_support::runtime_paths::rewrite(t).into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Build-time image decode + resample: `include_image!("icon.png", 64, 64)`.
#[proc_macro]
pub fn include_image(tokens: TokenStream) -> TokenStream {
    match preshape::include_image_impl(tokens) {
        Ok(t) => riode_macro_support::runtime_paths::rewrite(t).into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Bakes a string-literal asset path at its natural size, dispatched by
/// extension (`.svg` rasterized, anything else decoded). The `view!` lowering
/// emits this for `src="assets/…"`; explicit sizing belongs to the element's
/// own `w`/`h`, never to the macro.
#[proc_macro]
pub fn bake_src(tokens: TokenStream) -> TokenStream {
    match preshape::bake_src_impl(tokens) {
        Ok(t) => riode_macro_support::runtime_paths::rewrite(t).into(),
        Err(e) => e.to_compile_error().into(),
    }
}
