// Responsibility: Renders the size grammar's `Spec` and the box-spacing grammar's, at macro time.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{LitStr, Path};

/// `w="100vw"` → `<ty>::Vw(1.0)`, and the same words `Size::from_str` accepts.
///
/// The grammar is `riode-grammar::sizing`'s — the keywords, the five units as ratios, the `px` suffix
/// — so the attribute and the run-time twin cannot disagree again. They did: the attribute accepted
/// `w="100px"` and `Size::from("100px")` panicked.
pub(super) fn parse_size(syntax: SizeSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let ty = &syntax.ty;
    let prop = &syntax.prop;
    let raw = input.value();
    let spec = riode_grammar::sizing::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let number = |value: f32| finite_number(value, input.span(), prop, input);
    Ok(match spec {
        riode_grammar::sizing::Spec::Fixed(px) => {
            let px = number(px)?;
            quote! { #ty::Fixed(#px) }
        }
        riode_grammar::sizing::Spec::Percent(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Percent(#ratio) }
        }
        riode_grammar::sizing::Spec::Vw(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vw(#ratio) }
        }
        riode_grammar::sizing::Spec::Vh(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vh(#ratio) }
        }
        riode_grammar::sizing::Spec::Vmin(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vmin(#ratio) }
        }
        riode_grammar::sizing::Spec::Vmax(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vmax(#ratio) }
        }
        riode_grammar::sizing::Spec::Fit => quote! { #ty::Fit },
        // The two ends of the same measurement: `fit(min)` is the narrowest the content can be and
        // `fit(max)` the widest, both measured by the leaf rather than stated by the author.
        riode_grammar::sizing::Spec::FitMin => quote! { #ty::FitMin },
        riode_grammar::sizing::Spec::FitMax => quote! { #ty::FitMax },
        // The unstated size, spelled: `w="auto"` is a box giving its size back, which is how an arm
        // clears a stated one.
        riode_grammar::sizing::Spec::Auto => quote! { #ty::Auto },
        // The weight rides the size, so `w="fill(2)"` renders the variant that carries it. The
        // literal is suffixed (`2u16`) because the field is a `u16`, not an `i32`.
        riode_grammar::sizing::Spec::Fill { weight } => quote! { #ty::Fill { weight: #weight } },
        riode_grammar::sizing::Spec::Fold => quote! { #ty::Fold },
        // A bounded size is a `Sizing`, not a `Size`: the bound is written onto the same style field
        // `max_w`/`min_w` write, so `w="min(100%, 600pt)"` and `w="100%" max_w=600` are one box. The
        // inner size still renders through `#ty`, so a bound composes with every word the grammar has.
        riode_grammar::sizing::Spec::Min { size, bound } => {
            let inner = bounded_inner(*size, ty, prop, input)?;
            let bound = number(bound)?;
            quote! { ::riode::foundation::Sizing::of(#inner).capped(#bound) }
        }
        riode_grammar::sizing::Spec::Max { size, bound } => {
            let inner = bounded_inner(*size, ty, prop, input)?;
            let bound = number(bound)?;
            quote! { ::riode::foundation::Sizing::of(#inner).floored(#bound) }
        }
        // Both bounds: the one size a *weighted* box can state, and the reason `w=` needs no
        // function call. `Sizing::clamp` writes the same two fields `min-w`/`max-w` write, so
        // `w="clamp(240pt, fill, 480pt)"` and `w="fill" min-w=240 max-w=480` are one box.
        riode_grammar::sizing::Spec::Clamp {
            floor,
            size,
            ceiling,
        } => {
            let inner = bounded_inner(*size, ty, prop, input)?;
            let floor = number(floor)?;
            let ceiling = number(ceiling)?;
            quote! { ::riode::foundation::Sizing::clamp(#floor, #inner, #ceiling) }
        }
    })
}

/// The size inside a `min(…)`/`max(…)`, rendered the way the bare form would be.
///
/// A separate pass rather than a nested `parse_size` call, because the *property* and the span have
/// to survive: a refusal inside the bound names the attribute the author wrote, not an anonymous
/// string.
fn bounded_inner(
    size: riode_grammar::sizing::Spec,
    ty: &Path,
    prop: &LitStr,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    // The rendered text is short and already validated by the grammar, so the literal is rebuilt
    // rather than plumbed through the `Spec` tree.
    let rendered = render_plain(size);
    let literal = LitStr::new(&rendered, input.span());
    parse_size(
        SizeSyntax {
            prop: prop.clone(),
            ty: ty.clone(),
        },
        &literal,
    )
}

/// A `Spec` as the text the grammar reads back into a `Size`.
fn render_plain(spec: riode_grammar::sizing::Spec) -> String {
    use riode_grammar::sizing::Spec;
    match spec {
        // A size is laid out, so it renders back as points — and a written length names its unit, so
        // the `pt` is part of the text this function has to produce.
        Spec::Fixed(points) => format!("{points}pt"),
        Spec::Percent(ratio) => format!("{}%", ratio * 100.0),
        Spec::Vw(ratio) => format!("{}vw", ratio * 100.0),
        Spec::Vh(ratio) => format!("{}vh", ratio * 100.0),
        Spec::Vmin(ratio) => format!("{}vmin", ratio * 100.0),
        Spec::Vmax(ratio) => format!("{}vmax", ratio * 100.0),
        Spec::Fit => "fit".to_string(),
        Spec::FitMin => "fit(min)".to_string(),
        Spec::FitMax => "fit(max)".to_string(),
        Spec::Auto => "auto".to_string(),
        Spec::Fold => "fold".to_string(),
        Spec::Fill { weight } => format!("fill({weight})"),
        // Nested bounds render inside out, so `min(max(100pt, 30%), 600pt)` keeps both.
        Spec::Min { size, bound } => format!("min({}, {bound}pt)", render_plain(*size)),
        Spec::Max { size, bound } => format!("max({}, {bound}pt)", render_plain(*size)),
        // Inside out, like the two above: `clamp(120pt, max(auto, 30%), 400pt)` keeps its ceiling.
        Spec::Clamp {
            floor,
            size,
            ceiling,
        } => format!("clamp({floor}pt, {}, {ceiling}pt)", render_plain(*size)),
    }
}

/// One side or axis of a box: `pl="10%"`, `px="2px"`, `pt="8pt"`.
///
/// The same door a box's own tokens take, so a side cannot learn a unit the box does not honour (or
/// the other way round), and the value is an `Inset` rather than a number: a share of the containing
/// block and a device pixel are not widths yet.
pub(super) fn parse_box_side(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let side = riode_grammar::length::share(&raw, "a padding").map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(match side {
        riode_grammar::box_spacing::Side::Points(points) => {
            let points = finite_number(points, input.span(), prop, input)?;
            quote! { ::riode::foundation::Inset::distance(#points) }
        }
        riode_grammar::box_spacing::Side::Pixels(pixels) => {
            let pixels = finite_number(pixels, input.span(), prop, input)?;
            quote! { ::riode::foundation::Inset::pixel(#pixels) }
        }
        riode_grammar::box_spacing::Side::Percent(ratio) => {
            let ratio = finite_number(ratio, input.span(), prop, input)?;
            quote! { ::riode::foundation::Inset::share(#ratio) }
        }
    })
}

/// `Length` — a distance with its unit kept: `gap_x="2px"` is a device pixel and `gap_x="8pt"` is
/// not, and the two are different answers, not one number.
///
/// A share is refused by name rather than by the generic "not a length" sentence, because the reason
/// is different: the property has no box to take a share of.
pub(super) fn parse_length_value(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let measure = riode_grammar::length::parse(&raw, riode_grammar::length::Bare::Stated, "a distance")
        .map_err(|error| {
            syn::Error::new(
                input.span(),
                format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
            )
        })?;
    Ok(match measure {
        riode_grammar::length::Measure::Points(points) => {
            let points = finite_number(points.get(), input.span(), prop, input)?;
            quote! { ::riode::foundation::Length::points_value(#points) }
        }
        riode_grammar::length::Measure::Pixels(pixels) => {
            let pixels = finite_number(pixels.get(), input.span(), prop, input)?;
            quote! { ::riode::foundation::Length::pixels(#pixels) }
        }
    })
}

pub(super) fn parse_box_spacing(
    prop: &LitStr,
    ty: &Path,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = input.value();
    // One parser, in `riode-grammar`, the same one `Padding::from`/`Margin::from` call: the
    // attribute and the `&str` twin cannot disagree about what a box spacing is again.
    let spec = riode_grammar::box_spacing::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    // The form carries the precedence rank (`all` < axis < side, CSS's own), and a side the author
    // wrote `_` for stays unstated rather than becoming a zero — one constructor for both, so a later
    // `px=` still wins over `p="10pt 20pt"` and can still fill what `p="8pt _ _ 36pt"` left open.
    let form = match spec.arity {
        riode_grammar::box_spacing::Arity::All => quote! { ::riode::foundation::BoxForm::One },
        riode_grammar::box_spacing::Arity::Axis => quote! { ::riode::foundation::BoxForm::Axis },
        riode_grammar::box_spacing::Arity::Sides => quote! { ::riode::foundation::BoxForm::Sides },
    };
    let mut sides = [quote! {}, quote! {}, quote! {}, quote! {}];
    for (slot, side) in sides.iter_mut().zip(spec.sides()) {
        *slot = match side {
            Some(riode_grammar::box_spacing::Side::Points(value)) => {
                let value = finite_number(value, input.span(), prop, input)?;
                quote! { ::core::option::Option::Some(::riode::foundation::Inset::distance(#value)) }
            }
            Some(riode_grammar::box_spacing::Side::Percent(ratio)) => {
                let ratio = finite_number(ratio, input.span(), prop, input)?;
                quote! { ::core::option::Option::Some(::riode::foundation::Inset::share(#ratio)) }
            }
            Some(riode_grammar::box_spacing::Side::Pixels(pixels)) => {
                let pixels = finite_number(pixels, input.span(), prop, input)?;
                quote! { ::core::option::Option::Some(::riode::foundation::Inset::pixel(#pixels)) }
            }
            None => quote! { ::core::option::Option::None },
        };
    }
    let [top, right, bottom, left] = sides;
    Ok(quote! { #ty::of(#form, [#top, #right, #bottom, #left]) })
}

