// Responsibility: Macro AST lowering that registers an image task in .maiodb and emits its runtime handle.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse::Parser, punctuated::Punctuated, Lit, Token};

use maio_macro_support::{fit_within, read_asset, register_task, resolve_asset};
use riode_primitives_image_task::ImageTask;

use super::diagnostic::{input_span, warn};
use super::track::{track_dependencies, track_intended};
use super::util::{empty_image_source, BakedAsset};

/// Read, size, and register `rel_path`, returning the tokens that load the
/// baked artifact at runtime.
///
/// The source is tracked as a build dependency of the expanding crate, so an
/// edited or newly created file re-runs this expansion; the artifact itself is
/// deliberately *not* tracked, because it does not exist until the baker has
/// run and a crate cannot depend on its own output.
pub(crate) fn bake_image(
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

    let Some(original) = original_size(asset.bytes()) else {
        warn(span, &format!("`{rel_path}` is not a decodable image"));
        track_intended(asset.abs());
        return Ok(placeholder(target_w, target_h));
    };

    let (width, height) = fit_within(original, (target_w, target_h));
    let registration = register_task(&asset, &ImageTask { width, height }, span.into())
        .map_err(|err| syn::Error::new(span.into(), format!("maio registration failed: {err}")))?;

    track_dependencies(&[asset.abs(), registration.manifest.as_path()]);

    // The id leaves the macro as the canonical hex the journal prints, which is the only public
    // way to name an existing identity (`roadmap/audit.md` H9).
    let id = registration.id.as_hex();
    Ok(BakedAsset {
        tokens: quote! {
            ::riode::image::load_asset(
                #id,
                #width,
                #height,
                ::std::path::Path::new("target/assets"),
            )
        },
    })
}

fn placeholder(target_w: Option<f32>, target_h: Option<f32>) -> BakedAsset {
    let (w, h) = fit_within((1.0, 1.0), (target_w, target_h));
    BakedAsset {
        tokens: empty_image_source(w, h),
    }
}

/// Natural size, read from the header rather than by decoding the payload.
fn original_size(bytes: &[u8]) -> Option<(f32, f32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .map(|(w, h)| (w as f32, h as f32))
}

pub(crate) fn include_image_impl(input: proc_macro::TokenStream) -> syn::Result<TokenStream2> {
    let span = input_span(&input);
    let parser = Punctuated::<Lit, Token![,]>::parse_terminated;
    let args: Vec<Lit> = parser.parse(input)?.into_iter().collect();
    if args.len() != 3 {
        return Err(syn::Error::new(
            span.into(),
            "expected include_image!(path, w, h)",
        ));
    }
    let path = match &args[0] {
        Lit::Str(s) => s.value(),
        _ => {
            return Err(syn::Error::new_spanned(
                &args[0],
                "first arg must be path string",
            ))
        }
    };
    let int_arg = |lit: &Lit, what: &str| -> syn::Result<u32> {
        match lit {
            Lit::Int(v) => v.base10_parse::<u32>(),
            _ => Err(syn::Error::new_spanned(
                lit,
                format!("{what} must be positive integer"),
            )),
        }
    };
    let (w, h) = (int_arg(&args[1], "width")?, int_arg(&args[2], "height")?);
    let baked = bake_image(&path, Some(w as f32), Some(h as f32), span)?;
    Ok(baked.tokens)
}
