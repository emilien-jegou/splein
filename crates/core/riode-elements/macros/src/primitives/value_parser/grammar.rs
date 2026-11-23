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
        let result = if grammar == "enum" {
            enums::parse_enum(&content)?
        } else if grammar == "size" {
            let prop_ident: Ident = content.parse()?;
            let prop = LitStr::new(&prop_ident.to_string(), prop_ident.span());
            content.parse::<Token![,]>()?;
            let fill = content.parse()?;
            content.parse::<Token![,]>()?;
            let fit = content.parse()?;
            content.parse::<Token![,]>()?;
            let fold = content.parse()?;
            content.parse::<Token![,]>()?;
            let fixed = content.parse()?;
            content.parse::<Token![,]>()?;
            let percent = content.parse()?;
            content.parse::<Token![,]>()?;
            content.parse::<Token![;]>()?;
            let value = content.parse()?;
            Grammar::Size {
                syntax: SizeSyntax {
                    prop,
                    fill,
                    fit,
                    fold,
                    fixed,
                    percent,
                },
                value,
            }
        } else if grammar == "box_spacing" {
            let prop = content.parse()?;
            content.parse::<Token![,]>()?;
            let ty = content.parse()?;
            content.parse::<Token![,]>()?;
            content.parse::<Token![;]>()?;
            let value = content.parse()?;
            super::model::Grammar::BoxSpacing { prop, ty, value }
        } else if grammar == "px" || grammar == "number" || grammar == "bool" {
            let prop = content.parse()?;
            content.parse::<Token![,]>()?;
            content.parse::<Token![;]>()?;
            let value = content.parse()?;
            match grammar.to_string().as_str() {
                "px" => super::model::Grammar::Px { prop, value },
                "number" => super::model::Grammar::Number { prop, value },
                _ => super::model::Grammar::Boolean { prop, value },
            }
        } else if grammar == "integer" {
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
            Grammar::Integer {
                syntax: IntegerSyntax {
                    prop,
                    suffix,
                    min,
                    max,
                },
                value,
            }
        } else if grammar == "color" {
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
            Grammar::Color {
                syntax: ColorSyntax {
                    prop,
                    hex,
                    rgba,
                    named,
                },
                value,
            }
        } else if grammar == "ratio" {
            let prop = content.parse()?;
            content.parse::<Token![,]>()?;
            content.parse::<Token![;]>()?;
            let value = content.parse()?;
            super::model::Grammar::Ratio { prop, value }
        } else if grammar == "numeric_unit" {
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
            Grammar::NumericUnit {
                syntax: NumericUnitSyntax {
                    prop,
                    help,
                    default,
                    default_scale,
                    units,
                },
                value,
            }
        } else if grammar == "flags" {
            enums::parse_flags(&content)?
        } else if grammar == "stage_list" {
            let _prop: LitStr = content.parse()?;
            content.parse::<Token![,]>()?;
            let collection = content.parse()?;
            content.parse::<Token![,]>()?;
            let stage = content.parse()?;
            content.parse::<Token![,]>()?;
            let geo_fn = content.parse()?;
            content.parse::<Token![,]>()?;
            content.parse::<Token![;]>()?;
            let value = content.parse()?;
            Grammar::StageList {
                syntax: StageListSyntax {
                    collection,
                    stage,
                    geo_fn,
                },
                value,
            }
        } else if grammar == "passthrough" {
            super::model::Grammar::Passthrough(content.parse()?)
        } else {
            return Err(syn::Error::new(grammar.span(), "unknown literal grammar"));
        };
        if !input.is_empty() {
            return Err(input.error("unexpected tokens after property literal grammar"));
        }
        Ok(result)
    }
}
