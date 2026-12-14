// Responsibility: Parses generic property literal grammar declarations.

mod enums;

use super::model::{
    ColorSyntax, Grammar, IntegerSyntax, NumericUnitSyntax, SizeSyntax, StageListSyntax,
};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{braced, Ident, LitStr, Token};

impl Parse for Grammar {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let grammar = Ident::parse_any(input)?;
        let content;
        braced!(content in input);
        let result = match grammar.to_string().as_str() {
            "enum" => enums::parse_enum(&content)?,
            "size" => parse_size(&content)?,
            "box_spacing" => parse_box_spacing(&content)?,
            "length" | "number" | "bool" => parse_simple(&grammar, &content)?,
            "integer" => parse_integer(&content)?,
            "weight" => parse_weight(&content)?,
            "color" => parse_color(&content)?,
            "ratio" => parse_ratio(&content)?,
            "track" | "track_one" => parse_track(&grammar, &content)?,
            "span" | "at" => parse_pair(&grammar, &content)?,
            "gap" => parse_gap(&content)?,
            "place" => enums::parse_place(&content)?,
            "numeric_unit" => parse_numeric_unit(&content)?,
            "flags" => enums::parse_flags(&content)?,
            "stage_list" => parse_stage_list(&content)?,
            "shadow" => super::paint_syntax::parse_shadow(&content)?,
            "glyph_shadow" => super::paint_syntax::parse_glyph_shadow(&content)?,
            "outline" => super::paint_syntax::parse_outline(&content)?,
            "stroke" => super::paint_syntax::parse_stroke(&content)?,
            "filter" => super::paint_syntax::parse_filter(&content)?,
            "shape" | "mask_expr" | "transform_list" => {
                super::geometry::parse_two_literal(&grammar, &content)?
            }
            "paint" => super::paint_syntax::parse_paint(&content)?,
            "transition" => super::paint_syntax::parse_transition(&content)?,
            "drag" => super::drag::parse_drag_decl(&content)?,
            // One grammar, two props: `exit=` and `enter=` read the same words.
            "phases" | "enter" | "exit" => super::paint_syntax::parse_phases(&content)?,
            "timeline" => super::paint_syntax::parse_timeline(&content)?,
            "passthrough" => Grammar::Passthrough(content.parse()?),
            _ => return Err(syn::Error::new(grammar.span(), "unknown literal grammar")),
        };
        if !input.is_empty() {
            return Err(input.error("unexpected tokens after property literal grammar"));
        }
        Ok(result)
    }
}

fn parse_size(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop_ident: Ident = content.parse()?;
    let prop = LitStr::new(&prop_ident.to_string(), prop_ident.span());
    content.parse::<Token![,]>()?;
    let ty = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Size {
        syntax: SizeSyntax { prop, ty },
        value,
    })
}

fn parse_box_spacing(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let ty = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = super::box_tuple::parse_value(content)?;
    Ok(Grammar::BoxSpacing { prop, ty, value })
}

fn parse_simple(grammar: &Ident, content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(match grammar.to_string().as_str() {
        "length" => Grammar::Length { prop, value },
        "number" => Grammar::Number { prop, value },
        _ => Grammar::Boolean { prop, value },
    })
}

fn parse_integer(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let suffix = content.parse()?;
    content.parse::<Token![,]>()?;
    let min = content.parse()?;
    content.parse::<Token![,]>()?;
    let max = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Integer {
        syntax: IntegerSyntax {
            prop,
            suffix,
            min,
            max,
        },
        value,
    })
}

/// `weight { "fw", }` — the type weight, written as a word (`bold`) or a `wght` number (`700`).
///
/// A weight is the one scalar with no unit, so it gets a word set instead: the nine CSS names are
/// what a designer reads, and the number is what a variable font takes.
fn parse_weight(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Weight { prop, value })
}

fn parse_color(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let hex = content.parse()?;
    content.parse::<Token![,]>()?;
    let rgba = content.parse()?;
    content.parse::<Token![,]>()?;
    let mut named = Vec::new();
    while content.peek(LitStr) {
        let name = content.parse()?;
        content.parse::<Token![=>]>()?;
        let expression = content.parse()?;
        named.push((name, expression));
        if content.is_empty() {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Color {
        syntax: ColorSyntax {
            prop,
            hex,
            rgba,
            named,
        },
        value,
    })
}

fn parse_ratio(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Ratio { prop, value })
}

fn parse_gap(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop_ident: Ident = content.parse()?;
    let prop = LitStr::new(&prop_ident.to_string(), prop_ident.span());
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = super::box_tuple::parse_value(content)?;
    Ok(Grammar::Gap { prop, value })
}

fn parse_track(grammar: &Ident, content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop_ident: Ident = content.parse()?;
    let prop = LitStr::new(&prop_ident.to_string(), prop_ident.span());
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    // `Ident` compares with a `&str` through `==` on its own `Display`, so nothing is allocated
    // just to answer one question.
    Ok(if grammar == "track_one" {
        Grammar::TrackOne { prop, value }
    } else {
        Grammar::Track { prop, value }
    })
}

/// `span { span, ; (2, 1) }` — a pair written as parentheses, whose value is tokens.
///
/// The only grammar that reads tokens rather than a string, because the shape carries the meaning:
/// `(2, 1)` is a coordinate, and `_` inside it is placement's word rather than Rust's.
fn parse_pair(grammar: &Ident, content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop_ident: Ident = content.parse()?;
    let prop = LitStr::new(&prop_ident.to_string(), prop_ident.span());
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: proc_macro2::TokenStream = content.parse()?;
    Ok(if grammar == "at" {
        Grammar::At { prop, value }
    } else {
        Grammar::Span { prop, value }
    })
}

fn parse_numeric_unit(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let help = content.parse()?;
    content.parse::<Token![,]>()?;
    let default = content.parse()?;
    content.parse::<Token![,]>()?;
    let default_scale = content.parse()?;
    content.parse::<Token![,]>()?;
    let mut units = Vec::new();
    while content.peek(LitStr) {
        let suffix = content.parse()?;
        content.parse::<Token![=>]>()?;
        let constructor = content.parse()?;
        content.parse::<Token![,]>()?;
        let scale = content.parse()?;
        units.push((suffix, constructor, scale));
        if content.is_empty() {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::NumericUnit {
        syntax: NumericUnitSyntax {
            prop,
            help,
            default,
            default_scale,
            units,
        },
        value,
    })
}

fn parse_stage_list(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    let collection = content.parse()?;
    content.parse::<Token![,]>()?;
    let stage = content.parse()?;
    content.parse::<Token![,]>()?;
    let geo_fn = content.parse()?;
    content.parse::<Token![,]>()?;
    // `solid = <path>`: the stage a colour string names, so one slot can be written as a list, a
    // producer, or a colour.
    let keyword = Ident::parse_any(content)?;
    if keyword != "solid" {
        return Err(syn::Error::new(
            keyword.span(),
            "a stage list's fourth field is `solid = <path>`, the stage a colour string names",
        ));
    }
    content.parse::<Token![=]>()?;
    let solid = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::StageList {
        syntax: StageListSyntax {
            prop,
            collection,
            stage,
            geo_fn,
            solid,
        },
        value,
    })
}
