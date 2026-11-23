// Responsibility: Build-time value parsers declared by RSX property definitions.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use rstml::node::{KVAttributeValue, KeyedAttribute, KeyedAttributeValue};

type Parser = fn(&KeyedAttribute) -> syn::Result<Option<TokenStream2>>;

#[derive(Copy, Clone, PartialEq, Eq)]
enum Target {
    Group,
    Text,
    Image,
}

struct PropSyntax {
    target: Target,
    name: &'static str,
    parse: Parser,
}

macro_rules! prop_syntax {
    ($target:ident, $($name:literal => $parser:ident),+ $(,)?) => {
        &[$(PropSyntax { target: Target::$target, name: $name, parse: $parser },)+]
    };
}

// The declaration is the syntax contract for each property. The generic
// element lowering only looks up a parser and invokes it; it doesn't know the
// accepted spellings or the generated Rust representation.
const GROUP_DEFINITIONS: &[PropSyntax] = prop_syntax!(Group,
    "scroll" => parse_scroll,
    "direction" => parse_direction,
    "alignment" => parse_alignment,
    "distribution" => parse_distribution,
    "flow_wrap" => parse_flow_wrap,
    "align" => parse_phys_align,
    "align_h" => parse_phys_align,
    "align_v" => parse_phys_align,
    "anchor" => parse_anchor,
    "hit_test" => parse_hit_test,
    "layout_presence" => parse_layout_presence,
    "width" => parse_size,
    "height" => parse_size,
    "w" => parse_size,
    "h" => parse_size,
    "aspect_ratio" => parse_ratio,
    "x" => parse_px,
    "y" => parse_px,
    "scroll_offset_x" => parse_px,
    "scroll_offset_y" => parse_px,
    "overscroll" => parse_px,
    "z" => parse_i32,
    "z_index" => parse_i32,
    "gap" => parse_px,
    "gap_x" => parse_px,
    "gap_y" => parse_px,
    "p" => parse_px,
    "px" => parse_px,
    "py" => parse_px,
    "pt" => parse_px,
    "pb" => parse_px,
    "pl" => parse_px,
    "pr" => parse_px,
    "m" => parse_px,
    "mx" => parse_px,
    "my" => parse_px,
    "mt" => parse_px,
    "mb" => parse_px,
    "ml" => parse_px,
    "mr" => parse_px,
    "margin" => parse_margin,
    "padding" => parse_padding,
    "visible" => parse_bool,
    "clip" => parse_bool,
    "absolute" => parse_bool,
    "is_overlay" => parse_bool,
    "scrollable" => parse_bool,
    "isolate_children" => parse_bool,
    "fill" => parse_color,
    "blend" => parse_blend,
    "rounded" => parse_px,
    "squircle" => parse_px,
    "opacity" => parse_number,
    "material" => parse_material,
    "overlay" => parse_overlay,
    "effect" => parse_effect,
);
const TEXT_DEFINITIONS: &[PropSyntax] = prop_syntax!(Text,
    "width" => parse_size,
    "height" => parse_size,
    "w" => parse_size,
    "h" => parse_size,
    "color" => parse_color,
    "text_color" => parse_color,
    "align" => parse_text_align,
    "wrap" => parse_text_wrap,
    "overflow" => parse_text_overflow,
    "decoration" => parse_text_decoration,
    "line_height" => parse_line_height,
    "lh" => parse_line_height,
    "size" => parse_px,
    "s" => parse_px,
    "margin" => parse_margin,
    "blend" => parse_blend,
    "selectable" => parse_bool,
    "weight" => parse_u16,
    "max_lines" => parse_u32,
    "selection_fill" => parse_material,
);
const IMAGE_DEFINITIONS: &[PropSyntax] = prop_syntax!(Image,
    "fit" => parse_image_fit,
    "width" => parse_size,
    "height" => parse_size,
    "w" => parse_size,
    "h" => parse_size,
    "margin" => parse_margin,
);

fn literal_value(attr: &KeyedAttribute) -> Option<(String, Span)> {
    if let Some(syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(value),
        ..
    })) = crate::primitives::attr::attr_expr(attr)
    {
        return Some((value.value(), value.span()));
    }
    // A single bare keyword is convenient syntax (`scroll=vertical`). Only
    // reinterpret a direct path token; braces and qualified Rust paths remain
    // explicit Rust expressions.
    let KeyedAttributeValue::Value(value) = &attr.possible_value else {
        return None;
    };
    let KVAttributeValue::Expr(syn::Expr::Path(path)) = &value.value else {
        return None;
    };
    if path.qself.is_some() || path.path.leading_colon.is_some() || path.path.segments.len() != 1 {
        return None;
    }
    let ident = &path.path.segments[0].ident;
    Some((ident.to_string(), ident.span()))
}

fn is_bare_path(attr: &KeyedAttribute) -> bool {
    matches!(
        &attr.possible_value,
        KeyedAttributeValue::Value(value)
            if matches!(
                &value.value,
                KVAttributeValue::Expr(syn::Expr::Path(path))
                    if path.qself.is_none()
                        && path.path.leading_colon.is_none()
                        && path.path.segments.len() == 1
            )
    )
}

fn error(span: Span, prop: &str, input: &str, expected: &str) -> syn::Error {
    syn::Error::new(
        span,
        format!("invalid {prop} value `{input}`; expected {expected}"),
    )
}

fn variant(path: TokenStream2, name: &str, span: Span) -> syn::Result<Option<TokenStream2>> {
    let ident = syn::Ident::new(name, span);
    Ok(Some(quote! { #path::#ident }))
}

fn parse_enum(
    attr: &KeyedAttribute,
    prop: &str,
    expected: &str,
    variants: &[(&str, &[&str])],
    ty: TokenStream2,
) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let normalized = input
        .trim()
        .to_ascii_lowercase()
        .replace(['-', '_', ' '], "");
    let Some((variant_name, _)) = variants
        .iter()
        .find(|(_, aliases)| aliases.iter().any(|alias| *alias == normalized))
    else {
        return Err(error(span, prop, &input, expected));
    };
    variant(ty, variant_name, span)
}

fn parse_scroll(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "scroll",
        "`vertical`, `horizontal`, or `both`",
        &[
            ("Vertical", &["vertical", "y"]),
            ("Horizontal", &["horizontal", "x"]),
            ("Both", &["both", "xy"]),
        ],
        quote! { ::riode::prelude::ScrollAxis },
    )
}

fn parse_direction(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "direction",
        "`row`/`horizontal` or `column`/`vertical`",
        &[
            ("Horizontal", &["horizontal", "row", "x"]),
            ("Vertical", &["vertical", "column", "col", "y"]),
        ],
        quote! { ::riode::foundation::Direction },
    )
}

fn parse_alignment(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "alignment",
        "`start`, `center`, `end`, or `stretch`",
        &[
            ("Start", &["start"]),
            ("Center", &["center"]),
            ("End", &["end"]),
            ("Stretch", &["stretch"]),
        ],
        quote! { ::riode::foundation::Alignment },
    )
}

fn parse_distribution(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "distribution",
        "`start`, `center`, `end`, or `space-between`",
        &[
            ("Start", &["start"]),
            ("Center", &["center"]),
            ("End", &["end"]),
            ("SpaceBetween", &["spacebetween"]),
        ],
        quote! { ::riode::foundation::Distribution },
    )
}

fn parse_flow_wrap(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "flow_wrap",
        "`wrap` or `nowrap`",
        &[("Wrap", &["wrap"]), ("NoWrap", &["nowrap", "no", "none"])],
        quote! { ::riode::foundation::FlowWrap },
    )
}

fn parse_phys_align(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "alignment",
        "start/left, center, end/right, between, or stretch",
        &[
            ("Start", &["start", "left", "top", "before"]),
            ("Center", &["center", "middle"]),
            ("End", &["end", "right", "bottom", "after"]),
            ("Between", &["between", "spacebetween"]),
            ("Stretch", &["stretch"]),
        ],
        quote! { ::riode::foundation::PhysAlign },
    )
}

fn parse_anchor(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "anchor",
        "a standard anchor such as `top-left` or `center`",
        &[
            ("TopLeft", &["topleft"]),
            ("Top", &["top"]),
            ("TopRight", &["topright"]),
            ("Left", &["left"]),
            ("Center", &["center", "middle"]),
            ("Right", &["right"]),
            ("BottomLeft", &["bottomleft"]),
            ("Bottom", &["bottom"]),
            ("BottomRight", &["bottomright"]),
        ],
        quote! { ::riode::foundation::Anchor },
    )
}

fn parse_hit_test(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "hit_test",
        "`auto`, `opaque`, or `passthrough`",
        &[
            ("Auto", &["auto"]),
            ("Opaque", &["opaque"]),
            ("Passthrough", &["passthrough", "none"]),
        ],
        quote! { ::riode::prelude::HitTest },
    )
}

fn parse_layout_presence(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "layout_presence",
        "`present`, `absent`, or `placeholder`",
        &[
            ("Present", &["present"]),
            ("Absent", &["absent", "hidden"]),
            ("Placeholder", &["placeholder"]),
        ],
        quote! { ::riode::foundation::LayoutPresence },
    )
}

fn parse_integer(
    attr: &KeyedAttribute,
    prop: &str,
    suffix: &str,
    min: i64,
    max: i64,
) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let value = input
        .trim()
        .parse::<i64>()
        .map_err(|_| error(span, prop, &input, "an integer"))?;
    if !(min..=max).contains(&value) {
        return Err(error(
            span,
            prop,
            &input,
            "an integer in the target type's range",
        ));
    }
    let literal = syn::LitInt::new(&format!("{value}{suffix}"), span);
    Ok(Some(quote! { #literal }))
}

fn parse_i32(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_integer(
        attr,
        "integer prop",
        "i32",
        i32::MIN as i64,
        i32::MAX as i64,
    )
}

fn parse_u16(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_integer(attr, "integer prop", "u16", 0, u16::MAX as i64)
}

fn parse_u32(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_integer(attr, "integer prop", "u32", 0, u32::MAX as i64)
}

fn float_literal(value: f32, span: Span, prop: &str, input: &str) -> syn::Result<TokenStream2> {
    if !value.is_finite() {
        return Err(error(span, prop, input, "a finite number"));
    }
    let literal = syn::LitFloat::new(&format!("{value:?}"), span);
    Ok(quote! { #literal })
}

fn parse_number(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let value = input
        .trim()
        .parse::<f32>()
        .map_err(|_| error(span, "numeric prop", &input, "a number"))?;
    Ok(Some(float_literal(value, span, "numeric prop", &input)?))
}

fn parse_px(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let value = input
        .trim()
        .strip_suffix("px")
        .unwrap_or(input.trim())
        .trim()
        .parse::<f32>()
        .map_err(|_| error(span, "pixel value", &input, "a number with optional `px`"))?;
    Ok(Some(float_literal(value, span, "pixel value", &input)?))
}

fn parse_size(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let value = input.trim();
    let size = match value.to_ascii_lowercase().as_str() {
        "fill" | "stretch" => quote! { ::riode::foundation::Size::Fill },
        "fit" => quote! { ::riode::foundation::Size::Fit },
        "fold" => quote! { ::riode::foundation::Size::Fold },
        _ if value.ends_with('%') => {
            let percent = value[..value.len() - 1]
                .trim()
                .parse::<f32>()
                .map_err(|_| {
                    error(
                        span,
                        "size",
                        &input,
                        "fill, fit, fold, pixels, or a percentage",
                    )
                })?;
            let percent = float_literal(percent / 100.0, span, "size", &input)?;
            quote! { ::riode::foundation::Size::Percent(#percent) }
        }
        _ => {
            let px = value
                .strip_suffix("px")
                .unwrap_or(value)
                .trim()
                .parse::<f32>()
                .map_err(|_| {
                    error(
                        span,
                        "size",
                        &input,
                        "fill, fit, fold, pixels, or a percentage",
                    )
                })?;
            let px = float_literal(px, span, "size", &input)?;
            quote! { ::riode::foundation::Size::Fixed(#px) }
        }
    };
    Ok(Some(size))
}

fn parse_ratio(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let ratio = if let Some((a, b)) = input.split_once('/').or_else(|| input.split_once(':')) {
        let a = a.trim().parse::<f32>().ok();
        let b = b.trim().parse::<f32>().ok().filter(|b| *b != 0.0);
        a.zip(b).map(|(a, b)| a / b)
    } else {
        input.trim().parse::<f32>().ok()
    }
    .ok_or_else(|| error(span, "aspect_ratio", &input, "a number, `a/b`, or `a:b`"))?;
    Ok(Some(float_literal(ratio, span, "aspect_ratio", &input)?))
}

fn parse_bool(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    match input.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Ok(Some(quote! { true })),
        "false" | "no" | "off" => Ok(Some(quote! { false })),
        _ => Err(error(span, "boolean prop", &input, "`true` or `false`")),
    }
}

fn parse_margin(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_box_spacing(attr, "margin", quote! { ::riode::foundation::Margin })
}

fn parse_padding(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_box_spacing(attr, "padding", quote! { ::riode::foundation::Padding })
}

fn parse_box_spacing(
    attr: &KeyedAttribute,
    name: &str,
    ty: TokenStream2,
) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let values = input
        .split_whitespace()
        .map(|s| s.strip_suffix("px").unwrap_or(s).parse::<f32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error(span, name, &input, "one to four pixel values"))?;
    if !(1..=4).contains(&values.len()) {
        return Err(error(span, name, &input, "one to four pixel values"));
    }
    let top = values[0];
    let (right, bottom, left) = match values.as_slice() {
        [_] => (top, top, top),
        [_, x] => (*x, top, *x),
        [_, x, b] => (*x, *b, *x),
        [_, r, b, l] => (*r, *b, *l),
        _ => unreachable!(),
    };
    let top = float_literal(top, span, name, &input)?;
    let right = float_literal(right, span, name, &input)?;
    let bottom = float_literal(bottom, span, name, &input)?;
    let left = float_literal(left, span, name, &input)?;
    Ok(Some(
        quote! { #ty { top: #top, right: #right, bottom: #bottom, left: #left } },
    ))
}

fn parse_color(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let value = input.trim().to_ascii_lowercase();
    let color = match value.as_str() {
        "transparent" => quote! { ::riode::foundation::Color::TRANSPARENT },
        "black" => quote! { ::riode::foundation::Color::BLACK },
        "white" => quote! { ::riode::foundation::Color::WHITE },
        "red" => quote! { ::riode::foundation::Color::RED },
        "green" => quote! { ::riode::foundation::Color::GREEN },
        "blue" => quote! { ::riode::foundation::Color::BLUE },
        _ => {
            let hex = value
                .strip_prefix('#')
                .ok_or_else(|| error(span, "color", &input, "a named color or `#RRGGBB[AA]`"))?;
            let parsed = u32::from_str_radix(hex, 16)
                .ok()
                .filter(|_| matches!(hex.len(), 6 | 8))
                .ok_or_else(|| error(span, "color", &input, "a named color or `#RRGGBB[AA]`"))?;
            if hex.len() == 6 {
                quote! { ::riode::foundation::Color::hex(#parsed) }
            } else {
                let r = ((parsed >> 24) & 255) as f32 / 255.0;
                let g = ((parsed >> 16) & 255) as f32 / 255.0;
                let b = ((parsed >> 8) & 255) as f32 / 255.0;
                let a = (parsed & 255) as f32 / 255.0;
                let (r, g, b, a) = (
                    float_literal(r, span, "color", &input)?,
                    float_literal(g, span, "color", &input)?,
                    float_literal(b, span, "color", &input)?,
                    float_literal(a, span, "color", &input)?,
                );
                quote! { ::riode::foundation::Color::rgba(#r, #g, #b, #a) }
            }
        }
    };
    Ok(Some(color))
}

fn parse_blend(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "blend",
        "a supported blend mode",
        &[
            ("Normal", &["normal"]),
            ("Multiply", &["multiply"]),
            ("Screen", &["screen"]),
            ("Overlay", &["overlay"]),
            ("Darken", &["darken"]),
            ("Lighten", &["lighten"]),
            ("ColorDodge", &["colordodge"]),
            ("ColorBurn", &["colorburn"]),
            ("HardLight", &["hardlight"]),
            ("SoftLight", &["softlight"]),
            ("Difference", &["difference"]),
            ("Exclusion", &["exclusion"]),
            ("Hue", &["hue"]),
            ("Saturation", &["saturation"]),
            ("Color", &["color"]),
            ("Luminosity", &["luminosity"]),
            ("Additive", &["add", "additive"]),
        ],
        quote! { ::riode::foundation::BlendMode },
    )
}

fn parse_text_align(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "text align",
        "start/left, center, end/right, or justify",
        &[
            ("Start", &["start", "left"]),
            ("Center", &["center", "middle"]),
            ("End", &["end", "right"]),
            ("Justify", &["justify", "justified"]),
        ],
        quote! { ::riode::text::TextAlign },
    )
}

fn parse_text_wrap(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "text wrap",
        "wrap, nowrap, or balance",
        &[
            ("Wrap", &["wrap", "normal", "prewrap"]),
            ("NoWrap", &["nowrap", "no", "none"]),
            ("Balance", &["balance"]),
        ],
        quote! { ::riode::text::TextWrap },
    )
}

fn parse_text_overflow(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "text overflow",
        "clip or ellipsis",
        &[("Clip", &["clip"]), ("Ellipsis", &["ellipsis"])],
        quote! { ::riode::text::TextOverflow },
    )
}

fn parse_text_decoration(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    if input.trim().eq_ignore_ascii_case("none") {
        return Ok(Some(quote! { ::riode::text::TextDecoration::NONE }));
    }
    let mut result = quote! { ::riode::text::TextDecoration::NONE };
    let tokens = input
        .split(|c: char| c == '|' || c == ',' || c.is_whitespace())
        .filter(|item| !item.is_empty());
    for token in tokens {
        let stage = match token
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_'], "")
            .as_str()
        {
            "underline" => quote! { ::riode::text::TextDecoration::UNDERLINE },
            "linethrough" | "strike" => quote! { ::riode::text::TextDecoration::LINE_THROUGH },
            "overline" => quote! { ::riode::text::TextDecoration::OVERLINE },
            _ => {
                return Err(error(
                    span,
                    "text decoration",
                    &input,
                    "none, underline, line-through, or overline",
                ))
            }
        };
        result = quote! { (#result | #stage) };
    }
    Ok(Some(result))
}

fn parse_line_height(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    let Some((input, span)) = literal_value(attr) else {
        return Ok(None);
    };
    let text = input.trim();
    let value = if let Some(percent) = text.strip_suffix('%') {
        let n = percent
            .trim()
            .parse::<f32>()
            .map_err(|_| error(span, "line_height", &input, "a multiplier or pixel value"))?;
        let value = float_literal(n / 100.0, span, "line_height", &input)?;
        quote! { ::riode::text::LineHeight::Multiple(#value) }
    } else if let Some(px) = text.strip_suffix("px") {
        let n = px
            .trim()
            .parse::<f32>()
            .map_err(|_| error(span, "line_height", &input, "a multiplier or pixel value"))?;
        let value = float_literal(n, span, "line_height", &input)?;
        quote! { ::riode::text::LineHeight::Absolute(#value) }
    } else {
        let n = text
            .parse::<f32>()
            .map_err(|_| error(span, "line_height", &input, "a multiplier or pixel value"))?;
        let value = float_literal(n, span, "line_height", &input)?;
        quote! { ::riode::text::LineHeight::Multiple(#value) }
    };
    Ok(Some(value))
}

fn parse_image_fit(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    parse_enum(
        attr,
        "fit",
        "cover, center-crop, contain, fill, or none",
        &[
            ("Cover", &["cover", "crop"]),
            ("CenterCrop", &["centercrop", "center"]),
            ("Contain", &["contain"]),
            ("Fill", &["fill", "stretch"]),
            ("None", &["none", "native"]),
        ],
        quote! { ::riode::foundation::ImageFit },
    )
}

fn parse_material(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    if let Some(list) = stage_array(
        attr,
        quote! { ::riode::prelude::Material },
        quote! { ::riode::prelude::Stage },
    ) {
        return Ok(Some(list));
    }
    if matches!(
        crate::primitives::attr::attr_expr(attr),
        Some(syn::Expr::Closure(_))
    ) {
        let inner = crate::primitives::attr::attr_value_tokens(attr);
        return Ok(Some(quote! { ::riode::prelude::GeoFn(#inner) }));
    }
    Ok(None)
}

fn parse_overlay(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    Ok(stage_array(
        attr,
        quote! { ::riode::prelude::Overlay },
        quote! { ::riode::prelude::Stage },
    ))
}

fn parse_effect(attr: &KeyedAttribute) -> syn::Result<Option<TokenStream2>> {
    Ok(stage_array(
        attr,
        quote! { ::riode::foundation::Effect },
        quote! { ::riode::foundation::EffectStage },
    ))
}

fn stage_array(
    attr: &KeyedAttribute,
    ty: TokenStream2,
    stage: TokenStream2,
) -> Option<TokenStream2> {
    let syn::Expr::Array(array) = crate::primitives::attr::attr_expr(attr)? else {
        return None;
    };
    if !array.attrs.is_empty() {
        return None;
    }
    if array.elems.is_empty() {
        return Some(quote! { #ty::empty() });
    }
    let items = array.elems.into_iter();
    Some(quote! {
        #ty::from_boxes(::std::vec![
            #(::std::boxed::Box::new(#items) as ::std::boxed::Box<dyn #stage>),*
        ])
    })
}

pub fn lower_prop_value(
    target: &str,
    name: &str,
    attr: &KeyedAttribute,
) -> syn::Result<Option<TokenStream2>> {
    let target = match target {
        "g" | "group" => Target::Group,
        "text" => Target::Text,
        "img" | "image" => Target::Image,
        _ => return Ok(None),
    };
    let definition = GROUP_DEFINITIONS
        .iter()
        .find(|definition| definition.target == target && definition.name == name)
        .or_else(|| {
            TEXT_DEFINITIONS
                .iter()
                .chain(IMAGE_DEFINITIONS)
                .find(|definition| definition.target == target && definition.name == name)
        });
    let Some(definition) = definition else {
        return Ok(None);
    };
    match (definition.parse)(attr) {
        Err(_) if is_bare_path(attr) => Ok(None),
        result => result,
    }
}
