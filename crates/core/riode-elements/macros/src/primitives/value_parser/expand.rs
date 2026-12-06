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
        Grammar::BoxSpacing { prop, ty, value } => {
            super::layout::parse_box_spacing(&prop, &ty, &value)
        }
        Grammar::Px { prop, value } => super::scalar::parse_px(&prop, &value),
        Grammar::Number { prop, value } => super::scalar::parse_number(&prop, &value),
        Grammar::Boolean { prop, value } => super::scalar::parse_bool(&prop, &value),
        Grammar::Integer { syntax, value } => super::scalar::parse_integer(syntax, &value),
        Grammar::Color { syntax, value } => super::color::parse_color(syntax, &value),
        Grammar::NumericUnit { syntax, value } => {
            super::numeric::parse_numeric_unit(syntax, &value)
        }
        Grammar::Ratio { prop, value } => super::numeric::parse_ratio(&prop, &value),
        Grammar::Grid { prop, value } => super::grid::parse_grid(&prop, &value),
        Grammar::Gap { prop, value } => super::gap::parse_gap(&prop, &value),
        Grammar::Flags { syntax, value } => super::composite::parse_flags(syntax, &value),
        Grammar::StageList { syntax, value } => super::composite::parse_stage_list(syntax, value),
        Grammar::Shadow { prop, value } => {
            super::shadow::parse_shadow(
                &prop,
                &value,
                quote! { ::riode_primitives::primitives::Shadow },
            )
        }
        Grammar::GlyphShadow { prop, value } => {
            super::shadow::parse_shadow(
                &prop,
                &value,
                quote! { ::riode::scene::glyph_shadow::GlyphShadow },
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
        Grammar::Passthrough(value) => Ok(value),
    }
}

/// Lowers one `place=` literal: one token sets both axes, two tokens are
/// `<cross> <main>` (CSS `place-content` order). Each token is read through
/// its own table, so an unknown or axis-mismatched word is a compile error
/// naming the prop, the value, and the accepted vocabulary.
fn parse_place_pair(prop: LitStr, value: LitStr) -> syn::Result<TokenStream2> {
    const CROSS: &[(&str, &str)] = &[
        ("start", "Alignment::Start"),
        ("left", "Alignment::Start"),
        ("top", "Alignment::Start"),
        ("before", "Alignment::Start"),
        ("center", "Alignment::Center"),
        ("middle", "Alignment::Center"),
        ("end", "Alignment::End"),
        ("right", "Alignment::End"),
        ("bottom", "Alignment::End"),
        ("after", "Alignment::End"),
        ("stretch", "Alignment::Stretch"),
    ];
    const MAIN: &[(&str, &str)] = &[
        ("start", "Distribution::Start"),
        ("left", "Distribution::Start"),
        ("top", "Distribution::Start"),
        ("before", "Distribution::Start"),
        ("center", "Distribution::Center"),
        ("middle", "Distribution::Center"),
        ("end", "Distribution::End"),
        ("right", "Distribution::End"),
        ("bottom", "Distribution::End"),
        ("after", "Distribution::End"),
        ("between", "Distribution::SpaceBetween"),
        ("space-between", "Distribution::SpaceBetween"),
        ("around", "Distribution::Around"),
        ("space-around", "Distribution::Around"),
        ("evenly", "Distribution::Evenly"),
        ("space-evenly", "Distribution::Evenly"),
    ];
    let read = |table: &[(&str, &'static str)], token: &str| -> Option<&'static str> {
        table
            .iter()
            .find(|(name, _)| normalize(name) == normalize(token))
            .map(|(_, path)| *path)
    };
    let raw = value.value();
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let (cross, main) = match tokens.as_slice() {
        [one] => {
            let items = read(CROSS, one).ok_or_else(|| {
                syn::Error::new(value.span(), format!("invalid value for `{}`: `{}`. Use a cross-axis word (start, center, end, stretch) or a distribution word (between, around, evenly).", prop.value(), raw))
            })?;
            let justify = read(MAIN, one).unwrap_or("Distribution::Start");
            (items, justify)
        }
        [cross_token, main_token] => {
            let items = read(CROSS, cross_token).ok_or_else(|| {
                syn::Error::new(value.span(), format!("invalid cross value for `{}`: `{}`. Use start, center, end, or stretch.", prop.value(), cross_token))
            })?;
            let justify = read(MAIN, main_token).ok_or_else(|| {
                syn::Error::new(value.span(), format!("invalid main value for `{}`: `{}`. Use start, center, end, between, around, or evenly.", prop.value(), main_token))
            })?;
            (items, justify)
        }
        _ => {
            return Err(syn::Error::new(
                value.span(),
                format!(
                    "invalid value for `{}`: `{}`. Use one value, or two: the cross value first, then the main value.",
                    prop.value(),
                    raw
                ),
            ))
        }
    };
    let items = syn::parse_str::<syn::Path>(&format!("::riode::foundation::{cross}"))?;
    let justify = syn::parse_str::<syn::Path>(&format!("::riode::foundation::{main}"))?;
    Ok(quote! { ::riode::foundation::Place { items: #items, justify: #justify } })
}
