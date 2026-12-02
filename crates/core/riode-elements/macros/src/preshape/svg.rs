// Responsibility: Build-time SVG parsing, scale rasterization, and static pixel baking.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse::Parser, punctuated::Punctuated, Lit, Token};

use maio_macro_support::{fit_within, read_asset, resolve_asset};

use super::diagnostic::{input_span, warn};
use super::image::bake_image;
use super::track::{track_dependencies, track_intended};
use super::util::{bytes_literal, empty_image_source, BakedAsset};

/// Rasterize an SVG at expansion time and embed the pixels.
///
/// Vectors are the one source that cannot go through the journal yet: the
/// compiler has a raster processor for `image:rasterize`, not for SVG, so a
/// runtime re-bake has nothing to call. Rasterizing here keeps `from_static_rgba8`
/// correct; registering a `svg:rasterize` task is what would move it into the
/// pipeline with the rasters.
pub(crate) fn bake_svg(
    rel_path: &str,
    target_w: Option<f32>,
    target_h: Option<f32>,
    span: proc_macro::Span,
) -> syn::Result<BakedAsset> {
    let resolved = match resolve_asset(rel_path) {
        Ok(resolved) => resolved,
        Err(missing) => {
            warn(span, &missing.to_string());
            track_intended(&missing.intended);
            return Ok(placeholder(target_w, target_h));
        }
    };

    let asset = match read_asset(resolved) {
        Ok(asset) => asset,
        Err(err) => {
            warn(span, &format!("could not read `{rel_path}`: {err}"));
            return Ok(placeholder(target_w, target_h));
        }
    };

    let source = std::str::from_utf8(asset.bytes()).map_err(|_| {
        syn::Error::new(span.into(), format!("SVG `{rel_path}` is not UTF-8"))
    })?;

    let baked = render_markup(source, target_w, target_h, span.into(), &format!("`{rel_path}`"))?;
    track_dependencies(&[asset.abs()]);
    Ok(baked)
}

/// Bakes inline `<svg>…</svg>` markup written verbatim in a view (T4.1) —
/// the same rasterization an `include_svg!` file goes through.
pub(crate) fn bake_svg_markup(
    markup: &str,
    target_w: Option<f32>,
    target_h: Option<f32>,
    span: proc_macro2::Span,
) -> syn::Result<BakedAsset> {
    render_markup(markup, target_w, target_h, span, "inline svg")
}

/// Parses SVG markup, rasterizes it at the target size, and bakes the pixels.
fn render_markup(
    source: &str,
    target_w: Option<f32>,
    target_h: Option<f32>,
    span: proc_macro2::Span,
    label: &str,
) -> syn::Result<BakedAsset> {
    let tree = resvg::usvg::Tree::from_str(source, &resvg::usvg::Options::default())
        .map_err(|err| {
            syn::Error::new(
                span,
                format!("SVG parse failed for {label}: {err}"),
            )
        })?;

    let (orig_w, orig_h) = (tree.size().width(), tree.size().height());
    if !(orig_w > 0.0 && orig_h > 0.0) {
        return Err(syn::Error::new(
            span,
            format!("SVG {label} has zero size"),
        ));
    }

    let (width, height) = fit_within((orig_w, orig_h), (target_w, target_h));
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or_else(|| {
        syn::Error::new(
            span,
            format!("SVG {label} pixmap allocation failed at {width}x{height}"),
        )
    })?;

    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(width as f32 / orig_w, height as f32 / orig_h),
        &mut pixmap.as_mut(),
    );

    let bytes = bytes_literal(pixmap.data());
    Ok(BakedAsset {
        tokens: quote!(::riode::scene::ImageSource::from_static_rgba8(#width, #height, #bytes)),
    })
}

fn placeholder(target_w: Option<f32>, target_h: Option<f32>) -> BakedAsset {
    let (w, h) = fit_within((1.0, 1.0), (target_w, target_h));
    BakedAsset {
        tokens: empty_image_source(w, h),
    }
}

pub(crate) fn include_svg_impl(input: proc_macro::TokenStream) -> syn::Result<TokenStream2> {
    let span = input_span(&input);
    let parser = Punctuated::<Lit, Token![,]>::parse_terminated;
    let args: Vec<Lit> = parser.parse(input)?.into_iter().collect();
    if args.len() != 3 {
        return Err(syn::Error::new(
            span.into(),
            "expected include_svg!(\"assets/path.svg\", WIDTH, HEIGHT)",
        ));
    }
    let path = match &args[0] {
        Lit::Str(s) => s.value(),
        _ => {
            return Err(syn::Error::new_spanned(
                &args[0],
                "first argument must be the SVG path string",
            ))
        }
    };
    let int_arg = |lit: &Lit, what: &str| -> syn::Result<u32> {
        match lit {
            Lit::Int(v) => v.base10_parse::<u32>().map_err(|_| {
                syn::Error::new_spanned(lit, format!("{what} must be a positive integer"))
            }),
            _ => Err(syn::Error::new_spanned(
                lit,
                format!("{what} must be a positive integer"),
            )),
        }
    };
    let (w, h) = (int_arg(&args[1], "width")?, int_arg(&args[2], "height")?);
    let baked = bake_svg(&path, Some(w as f32), Some(h as f32), span)?;
    Ok(baked.tokens)
}

/// `bake_src!("path")` / `bake_src!("path", w, h)` — the string-literal `src=`
/// bridge emitted by the generic `view!` lowering. Extension-dispatched:
/// `.svg` rasterizes, anything else decodes. Target dims are optional and
/// only forwarded when the element declared literal `w` *and* `h`.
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

    let baked = if path.value().to_ascii_lowercase().ends_with(".svg") {
        bake_svg(&path.value(), target_w, target_h, span)?
    } else {
        bake_image(&path.value(), target_w, target_h, span)?
    };
    Ok(baked.tokens)
}
