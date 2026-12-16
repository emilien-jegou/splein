// Responsibility: Reading SVG markup at expansion time and handing it to the engine as text.

//! An SVG is a *document*, not a picture: the compiler reads the file, refuses a malformed one while
//! the author is still looking at their `src=`, and passes the markup on as a `&'static str`. The
//! element parses it once at build and paints the paths (`crates/core/riode-svg`,
//! `primitives/src/svg.rs`) — nothing here rasterizes, and nothing here needs a rasterizer.
//!
//! Validation runs **our own** parser, not a second opinion: the same `SvgTree::parse` the element
//! calls, so a file that compiles is a file that draws.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse::Parser, punctuated::Punctuated, Lit, Token};

use maio_macro_support::{read_asset, resolve_asset};

use super::diagnostic::{input_span, warn};
use super::track::{track_dependencies, track_intended};

/// The markup of `rel_path`, as a `&'static str` the element can parse.
pub(crate) fn svg_markup(rel_path: &str, span: proc_macro::Span) -> syn::Result<TokenStream2> {
    let resolved = match resolve_asset(rel_path) {
        Ok(resolved) => resolved,
        Err(missing) => {
            warn(span, &missing.to_string());
            track_intended(&missing.intended);
            return Ok(empty());
        }
    };
    let asset = match read_asset(resolved) {
        Ok(asset) => asset,
        Err(err) => {
            warn(span, &format!("could not read `{rel_path}`: {err}"));
            return Ok(empty());
        }
    };
    let source = std::str::from_utf8(asset.bytes()).map_err(|_| {
        syn::Error::new(span.into(), format!("SVG `{rel_path}` is not UTF-8"))
    })?;
    let tokens = markup_literal(source, span.into(), &format!("`{rel_path}`"))?;
    track_dependencies(&[asset.abs()]);
    Ok(tokens)
}

/// The body of an inline `<svg>` written verbatim in a view, as a whole document.
///
/// The author writes the document's *contents* — its paths and groups — because a raw-text body cannot
/// contain its own `</svg>`: the parser stops there, and a nested root would be truncated at the inner
/// tag. So the root is stated here, with the tag's own box as the coordinate system, which is the one
/// thing the body cannot say about itself.
pub(crate) fn inline_markup(
    body: &str,
    width: f32,
    height: f32,
    span: proc_macro2::Span,
) -> syn::Result<TokenStream2> {
    let document = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#
    );
    markup_literal(&document, span, "inline svg")
}

/// `markup` validated, then emitted as the string literal it is.
///
/// The parse is thrown away on purpose. Emitting the parsed tree as code would mean kilobytes of path
/// data per icon in the expansion, and the element parses once per *build*, which is not a cost a
/// frame pays — so the parse here buys the diagnostic and nothing else.
fn markup_literal(source: &str, span: proc_macro2::Span, label: &str) -> syn::Result<TokenStream2> {
    if source.trim().is_empty() {
        return Err(syn::Error::new(
            span,
            format!("SVG {label} has no markup in it"),
        ));
    }
    riode_svg::SvgTree::parse(source).map_err(|err| {
        syn::Error::new(span, format!("SVG parse failed for {label}: {err}"))
    })?;
    let tokens = syn::LitStr::new(source, span);
    Ok(quote!(#tokens))
}

/// What a document that could not be found expands to: no markup, so the element paints nothing rather
/// than the build failing over an asset the author is still writing.
fn empty() -> TokenStream2 {
    let empty = syn::LitStr::new("", proc_macro2::Span::call_site());
    quote!(#empty)
}

/// `include_svg!("assets/icon.svg")` — the document, as markup the element parses.
///
/// The size it is drawn at is the *view's* business (`w=`, `h=`), never this macro's: a vector has no
/// baked size, so a width here would be a number with nowhere to go.
pub(crate) fn include_svg_impl(input: proc_macro::TokenStream) -> syn::Result<TokenStream2> {
    let span = input_span(&input);
    let parser = Punctuated::<Lit, Token![,]>::parse_terminated;
    let args: Vec<Lit> = parser.parse(input)?.into_iter().collect();
    let path = match args.first() {
        Some(Lit::Str(s)) => s.value(),
        Some(other) => {
            return Err(syn::Error::new_spanned(
                other,
                "first argument must be the SVG path string",
            ))
        }
        None => String::new(),
    };
    if args.len() > 1 {
        return Err(syn::Error::new(
            span.into(),
            "include_svg! takes a path and nothing else — an SVG is drawn at whatever size its box \
             is, so a width here has nowhere to go: state `w=`/`h=` on the `<svg>` instead",
        ));
    }
    svg_markup(&path, span)
}

/// `bake_src!("path")` / `bake_src!("path", w, h)` — the string-literal `src=` bridge emitted by the
/// generic `view!` lowering for a leaf that draws *pixels*.
///
/// An `.svg` is refused by name: `<img>` draws a bitmap, and a document handed to it would have to be
/// rasterized at build time — which is the shortcut the `<svg>` tag exists to remove.
pub(crate) fn bake_src_impl(tokens: proc_macro::TokenStream) -> syn::Result<TokenStream2> {
    let span = input_span(&tokens);
    let parser =
        |input: syn::parse::ParseStream| -> syn::Result<(syn::LitStr, Option<f32>, Option<f32>)> {
            let path: syn::LitStr = input.parse()?;
            let mut target_w = None;
            let mut target_h = None;
            if input.peek(syn::Token![,]) {
                input.parse::<syn::Token![,]>()?;
                target_w = Some(input.parse::<syn::LitFloat>()?.base10_parse::<f32>()?);
                input.parse::<syn::Token![,]>()?;
                target_h = Some(input.parse::<syn::LitFloat>()?.base10_parse::<f32>()?);
            }
            Ok((path, target_w, target_h))
        };
    let (path, target_w, target_h) = Parser::parse2(parser, tokens.into())?;

    if path.value().to_ascii_lowercase().ends_with(".svg") {
        return Err(syn::Error::new_spanned(
            &path,
            "a `.svg` is a document, not a bitmap: `<img>` would have to rasterize it at build time \
             and the icon would be wrong at every other size. Use `<svg src=\"…\"/>`.",
        ));
    }
    let baked = super::image::bake_image(&path.value(), target_w, target_h, span)?;
    Ok(baked.tokens)
}
