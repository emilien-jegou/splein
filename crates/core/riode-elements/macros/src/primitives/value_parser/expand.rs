// Responsibility: Dispatches parsed property grammars to value converters.

use super::model::*;
use super::scalar::normalize;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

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
        Grammar::Passthrough(value) => Ok(value),
    }
}
