// Responsibility: Exports the vocabulary's whole proc-macro surface — `view!`, the two derives, the
// literal grammars and the build-time asset macros — from one crate.

#![feature(proc_macro_diagnostic, proc_macro_tracked_env, proc_macro_tracked_path)]

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod bundle_apply;
mod bundle_namespace;
mod engine;
mod grammar;
mod leaf_element;
mod preshape;
mod props_bundle;
mod value_parser;
mod view_props;
mod primitives {
    pub(crate) mod attr;
}

/// RSX over the element builder DSL.
///
/// One proc-macro crate for one runtime crate (`roadmap/crate.md`, C2). The two halves this used to be
/// split into — the view lowering and the property machinery — ask the same questions of the same
/// attribute table, and the split only bought `riode-primitives` a second dependency whose macros it
/// then had to re-export through `__private` so its own generated code could reach them.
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

/// A document, as markup the `<svg>` element parses: `include_svg!("icon.svg")`.
///
/// The file is read and validated while compiling — a malformed document is a build error on this
/// line — and what ships is the text. Nothing is rasterized: the size a vector draws at is its box's.
/// The path is relative to the crate root, the same resolution `include_image!` uses.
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

/// Decodes a string-literal bitmap path at its natural size. The `view!` lowering emits this for
/// `src="assets/…"` on a leaf that draws pixels; explicit sizing belongs to the element's own `w`/`h`,
/// never to the macro.
///
/// A `.svg` is refused by name: an image leaf would have to rasterize it at build time, and `<svg>`
/// is the tag that draws a document instead.
#[proc_macro]
pub fn bake_src(tokens: TokenStream) -> TokenStream {
    match preshape::bake_src_impl(tokens) {
        Ok(t) => riode_macro_support::runtime_paths::rewrite(t).into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Generic literal-grammar backend called by property-owned macros.
#[proc_macro]
pub fn parse_prop(tokens: TokenStream) -> TokenStream {
    match value_parser::expand(tokens.into()) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// The transition grammar at the call site: `transition!("spring:bouncy")`.
///
/// The literal is parsed by `riode-grammar` while compiling — the *same* parser the
/// `transition="…"` attribute lowers through — so a typo is a build error at whichever of the two the
/// author wrote, never a panic in the app. Expands to the typed constructor a caller would have
/// written: `Transition::snappy()`, `Transition::ease(0.3).out_cubic()`.
#[proc_macro]
pub fn transition(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::transition_macro(tokens.into()))
}

/// The filter grammar at the call site: `filter!("grayscale, saturate 0.5")`.
///
/// Expands to the `ColorMatrix` the `filter="…"` attribute expands to — one composed matrix per
/// member, left to right — so `filter={filter!("…")}` and the attribute are the same value.
#[proc_macro]
pub fn filter(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::filter_macro(tokens.into()))
}

/// The glyph-shadow grammar at the call site: `glyph_shadow!("0pt 2pt 4pt #00000066")`.
///
/// The same string grammar `shadow=` takes, lowered to the run's `GlyphShadow`: one colour, layered
/// falloff. `glyph_shadow!("none")` is the identity.
#[proc_macro]
pub fn glyph_shadow(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::glyph_shadow_macro(tokens.into()))
}

/// The drag grammar at the call site: `drag!("x snap=0,110,220 elastic=0.15 momentum")`.
///
/// Expands to the `DragSpec` chain — one call per decision the literal made — so the spec stays a
/// plain value that can be stored, passed or defaulted.
#[proc_macro]
pub fn drag(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::drag_macro(tokens.into()))
}

/// Derives the marker type and constructor contract for an element-owned prop.
#[proc_macro_derive(ViewProps, attributes(prop))]
pub fn view_props(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match view_props::expand(input) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Runs one grammar macro's expansion: the shared runtime-path rewrite, then a parse error as a
/// compile error at the literal.
fn grammar_entry(result: syn::Result<proc_macro2::TokenStream>) -> TokenStream {
    match result {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}
