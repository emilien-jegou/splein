// Responsibility: Dispatches parsed property grammars to value converters.

use super::model::*;
use super::scalar::normalize;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn expand(input: TokenStream2) -> syn::Result<TokenStream2> {
    match syn::parse2::<Grammar>(input)? {
        Grammar::Enum {
            prop,
            help,
            value,
            variants,
        } => {
            let normalized = normalize(&value.value());
            let Some((_, output)) = variants
                .iter()
                .find(|(literal, _)| normalize(&literal.value()) == normalized)
            else {
                return Err(syn::Error::new(
                    value.span(),
                    format!(
                        "invalid value for `{}`: `{}`. {}",
                        prop.value(),
                        value.value(),
                        help.value()
                    ),
                ));
            };
            Ok(quote! { #output })
        }
        Grammar::Size { syntax, value } => super::layout::parse_size(syntax, &value),
        Grammar::BoxSpacing { prop, ty, value } => match value {
            Value::Text(text) => super::layout::parse_box_spacing(&prop, &ty, &text),
            Value::Tokens(tokens) => super::box_tuple::parse_box_tuple(&prop, &ty, &tokens),
        },
        Grammar::Length { prop, value } => super::scalar::parse_length(&prop, &value),
        Grammar::BoxSide { prop, value } => super::layout::parse_box_side(&prop, &value),
        Grammar::LengthValue { prop, value } => super::layout::parse_length_value(&prop, &value),
        Grammar::Number { prop, value } => super::scalar::parse_number(&prop, &value),
        Grammar::Boolean { prop, value } => super::scalar::parse_bool(&prop, &value),
        Grammar::Integer { syntax, value } => super::scalar::parse_integer(syntax, &value),
        Grammar::Weight { prop, value } => super::scalar::parse_weight(&prop, &value),
        Grammar::Color { syntax, value } => super::color::parse_color(syntax, &value),
        Grammar::NumericUnit { syntax, value } => {
            super::numeric::parse_numeric_unit(syntax, &value)
        }
        Grammar::Ratio { prop, value } => super::numeric::parse_ratio(&prop, &value),
        Grammar::Track { prop, value } => super::track::parse_track(&prop, &value),
        Grammar::TrackOne { prop, value } => super::track::parse_track_one(&prop, &value),
        Grammar::Gap { prop, value } => match value {
            Value::Text(text) => super::gap::parse_gap(&prop, &text),
            Value::Tokens(tokens) => super::box_tuple::parse_gap_tuple(&prop, &tokens),
        },
        Grammar::Flags { syntax, value } => super::composite::parse_flags(syntax, &value),
        Grammar::StageList { syntax, value } => super::composite::parse_stage_list(syntax, value),
        Grammar::Shadow { prop, value } => {
            super::shadow::parse_shadow(
                &prop,
                &value,
                quote! { ::riode_primitives::primitives::Shadow },
                Some(quote! { ::riode_primitives::primitives::Shadow::elevation(0.0) }),
            )
        }
        Grammar::GlyphShadow { prop, value } => {
            super::shadow::parse_shadow(
                &prop,
                &value,
                quote! { ::riode::scene::glyph_shadow::GlyphShadow },
                // No run-time parser: the glyph shadow is built from the parsed ops at expansion.
                None,
            )
        }
        Grammar::Filter { prop, value } => super::filter::parse_filter(&prop, &value),
        Grammar::Outline { prop, value } => super::paint::parse_outline(&prop, &value),
        Grammar::Stroke { prop, value } => super::paint::parse_stroke(&prop, &value),
        Grammar::Shape { prop, value } => super::geometry::parse_shape(&prop, &value),
        Grammar::MaskExpr { prop, value } => super::mask_expr::parse_mask_expr(&prop, &value),
        Grammar::TransformList { prop, value } => {
            super::geometry::parse_transform_list(&prop, &value)
        }
        Grammar::Paint {
            prop,
            hex,
            rgba,
            gradient_ctor,
            named,
            value,
        } => super::paint::parse_paint(
            ColorSyntax {
                prop,
                hex,
                rgba,
                named,
            },
            &gradient_ctor,
            &value,
        ),
        Grammar::Transition { prop, value } => super::transition::parse_transition(&prop, &value),
        Grammar::Drag { prop, value } => super::drag::parse_drag(&prop, &value),
        Grammar::Phases { prop, value } => super::phases::parse_phases(&prop, &value),
        Grammar::Timeline { prop, value } => super::timeline::parse_timeline(&prop, &value),
        Grammar::Place { prop, value } => parse_place_pair(prop, value),
        Grammar::Span { prop, value } => super::pair::parse_span(&prop, &value),
        Grammar::At { prop, value } => super::pair::parse_at(&prop, &value),
        Grammar::Passthrough(value) => Ok(value),
    }
}

/// Lowers one `place=` literal: one token sets both axes, two are `<cross> <main>`.
///
/// The words are `riode-grammar::place`'s, the same tables `Place::from_str`, `items=` and
/// `justify=` read, so `place="end between"` and `justify=between` cannot disagree about what
/// `between` means. What this function adds is the two enum paths and the span.
fn parse_place_pair(prop: LitStr, value: LitStr) -> syn::Result<TokenStream2> {
    let raw = value.value();
    let spec = riode_grammar::place::parse(&raw).map_err(|error| {
        syn::Error::new(
            value.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let items = alignment_path(spec.items);
    let justify = distribution_path(spec.justify);
    Ok(quote! { ::riode::foundation::Place { items: #items, justify: #justify } })
}

/// The `Alignment` variant a cross-axis word means.
fn alignment_path(alignment: riode_grammar::place::Alignment) -> syn::Path {
    use riode_grammar::place::Alignment;
    let variant = match alignment {
        Alignment::Start => "Start",
        Alignment::Center => "Center",
        Alignment::End => "End",
        Alignment::Stretch => "Stretch",
        Alignment::Baseline => "Baseline",
        Alignment::BaselineLast => "BaselineLast",
    };
    syn::parse_str(&format!("::riode::foundation::Alignment::{variant}"))
        .expect("the alignment path is valid")
}

/// The `Distribution` variant a main-axis word means.
fn distribution_path(distribution: riode_grammar::place::Distribution) -> syn::Path {
    use riode_grammar::place::Distribution;
    let variant = match distribution {
        Distribution::Start => "Start",
        Distribution::Center => "Center",
        Distribution::End => "End",
        Distribution::SpaceBetween => "SpaceBetween",
        Distribution::Around => "Around",
        Distribution::Evenly => "Evenly",
    };
    syn::parse_str(&format!("::riode::foundation::Distribution::{variant}"))
        .expect("the distribution path is valid")
}
