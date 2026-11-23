// Responsibility: Models property-supplied literal grammar declarations.

use proc_macro2::TokenStream as TokenStream2;
use syn::{Expr, LitStr, Path};

pub(super) enum Grammar {
    Enum {
        prop: LitStr,
        help: LitStr,
        value: LitStr,
        variants: Vec<(LitStr, Expr)>,
    },
    Size {
        syntax: SizeSyntax,
        value: LitStr,
    },
    BoxSpacing {
        prop: LitStr,
        ty: Path,
        value: LitStr,
    },
    Px {
        prop: LitStr,
        value: LitStr,
    },
    Number {
        prop: LitStr,
        value: LitStr,
    },
    Boolean {
        prop: LitStr,
        value: LitStr,
    },
    Integer {
        syntax: IntegerSyntax,
        value: LitStr,
    },
    Color {
        syntax: ColorSyntax,
        value: LitStr,
    },
    NumericUnit {
        syntax: NumericUnitSyntax,
        value: LitStr,
    },
    Ratio {
        prop: LitStr,
        value: LitStr,
    },
    Flags {
        syntax: FlagsSyntax,
        value: LitStr,
    },
    StageList {
        syntax: StageListSyntax,
        value: TokenStream2,
    },
    Passthrough(TokenStream2),
}

pub(super) struct SizeSyntax {
    pub(super) prop: LitStr,
    pub(super) fill: Path,
    pub(super) fit: Path,
    pub(super) fold: Path,
    pub(super) fixed: Path,
    pub(super) percent: Path,
}

pub(super) struct IntegerSyntax {
    pub(super) prop: LitStr,
    pub(super) suffix: LitStr,
    pub(super) min: syn::LitInt,
    pub(super) max: syn::LitInt,
}

pub(super) struct ColorSyntax {
    pub(super) prop: LitStr,
    pub(super) hex: Path,
    pub(super) rgba: Path,
    pub(super) named: Vec<(LitStr, Expr)>,
}

pub(super) struct NumericUnitSyntax {
    pub(super) prop: LitStr,
    pub(super) help: LitStr,
    pub(super) default: Path,
    pub(super) default_scale: syn::LitFloat,
    pub(super) units: Vec<(LitStr, Path, syn::LitFloat)>,
}

pub(super) struct FlagsSyntax {
    pub(super) prop: LitStr,
    pub(super) help: LitStr,
    pub(super) none: Expr,
    pub(super) flags: Vec<(LitStr, Expr)>,
}

pub(super) struct StageListSyntax {
    pub(super) collection: Path,
    pub(super) stage: Path,
    pub(super) geo_fn: Path,
}
