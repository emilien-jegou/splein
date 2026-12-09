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
    /// A type weight: the `wght` number, or the word for one (`bold`).
    Weight {
        prop: LitStr,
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
    /// The `gap=` vocabulary: one value for both axes, or `"<main> <cross>"`.
    Gap {
        prop: LitStr,
        value: LitStr,
    },
    /// The `cols=` vocabulary: a count, or `repeat(auto-fit|auto-fill, <min>)`.
    ///
    /// Lowered to `foundation::GridCols` here rather than through `From<&str>`, so a wrong
    /// spelling is a compile error and not a panic at startup.
    Grid {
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
    /// The same string grammar `shadow=` takes, lowered to the engine's
    /// glyph-run shadow payload (`scene::glyph_shadow`) instead of the box
    /// stage's `ShadowProp`.
    GlyphShadow {
        prop: LitStr,
        value: LitStr,
    },
    /// A CSS-shaped shadow: offsets, optional spread, optional colour —
    /// lowered to the stage's args tuple at macro expansion.
    Shadow {
        prop: LitStr,
        value: LitStr,
    },
    /// A colour-matrix filter list: comma-separated `name [number]` members
    /// — the CSS filter-function grammar — lowered to `FilterProp` chain
    /// appends at macro expansion.
    Filter {
        prop: LitStr,
        value: LitStr,
    },
    /// An outset ring: width, colour, optional `outline-offset` gap.
    Outline {
        prop: LitStr,
        value: LitStr,
    },
    /// An inset border: width, optional colour.
    Stroke {
        prop: LitStr,
        value: LitStr,
    },
    /// A clip shape: `rect`, `rounded r…`, `squircle r [exponent]`.
    Shape {
        prop: LitStr,
        value: LitStr,
    },
    /// A mask expression: `term ((plus|minus|and) term)*` over
    /// `box(r[, feather])`, `ellipse([feather])`, `band(angle, width[, feather])`.
    MaskExpr {
        prop: LitStr,
        value: LitStr,
    },
    /// A transform list: `(translate|scale|rotate) number…`, left to right.
    TransformList {
        prop: LitStr,
        value: LitStr,
    },
    /// A paint: everything the colour grammar accepts, plus
    /// `linear-gradient(<angle>deg, <stop>, …)` — stops are colours, or
    /// `<fraction> <colour>` pairs.
    Paint {
        prop: LitStr,
        hex: Path,
        rgba: Path,
        gradient_ctor: Path,
        named: Vec<(LitStr, Expr)>,
        value: LitStr,
    },
    /// The `exit=`/`enter=` phase grammar. Checked while compiling and passed
    /// through as the literal: the phase's transition is the element's own
    /// `transition=`, which does not exist until the element is built.
    Phases {
        prop: LitStr,
        value: LitStr,
    },
    /// The `timeline=` grammar: `view entry 0% cover 40%`. Checked while compiling and passed
    /// through as the literal, exactly like [`Grammar::Phases`] and for the same reason — the band
    /// is resolvable only against a box the engine has measured, so there is nothing to render.
    Timeline {
        prop: LitStr,
        value: LitStr,
    },
    /// The `transition=` grammar: `spring:snappy`, `spring:bounce=0.4`,
    /// `timed:300ms:ease-out`. Lowered to a `Transition` expression while
    /// expanding, through the same parser `transition!(…)` uses — so the
    /// attribute and the call site cannot disagree, and a misspelling is a
    /// build error instead of a startup panic.
    ///
    /// The prop is registered `BUILTIN | LITERAL`: a non-literal value
    /// (`transition=t`) still reaches the setter, which is what keeps the
    /// `Props` bundle and the conditional path working.
    Transition {
        prop: LitStr,
        value: LitStr,
    },
    /// The `drag=` grammar: `x snap=0,110,220 elastic=0.15 momentum`. Lowered to
    /// a `DragSpec` chain while expanding, through the same parser `drag!(…)`
    /// uses — so `drag="…"` on the box and `drag!("…").bind()` are one
    /// vocabulary, one spec and one wiring.
    ///
    /// The prop is registered `BUILTIN | LITERAL`: a spec built from live data
    /// (`drag={spec}`) still reaches the setter, which is what the literal form
    /// cannot say.
    Drag {
        prop: LitStr,
        value: LitStr,
    },
    Passthrough(TokenStream2),
    /// The `place=` pair: `<cross>` or `<cross> <main>`, CSS `place-content`.
    Place {
        prop: LitStr,
        value: LitStr,
    },
}

/// The `size` grammar's declaration: the prop name and the type it lowers to.
///
/// One type path rather than one path per variant: the grammar owns the
/// *vocabulary* (`fill`, `fit`, `fold`, px, `%`, `vw`/`vh`/`vmin`/`vmax`), and
/// the variant each word means is part of that vocabulary, not something the
/// caller should restate five times.
pub(super) struct SizeSyntax {
    pub(super) prop: LitStr,
    pub(super) ty: Path,
}

pub(super) struct IntegerSyntax {
    pub(super) prop: LitStr,
    pub(super) suffix: LitStr,
    pub(super) min: syn::LitInt,
    pub(super) max: syn::LitInt,
}

/// The colour grammar's declaration — cloneable so one value can parse each
/// material of a `fill` list independently.
#[derive(Clone)]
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
    /// The property's own name, for the messages a bad value produces.
    pub(super) prop: LitStr,
    pub(super) collection: Path,
    pub(super) stage: Path,
    pub(super) geo_fn: Path,
    /// The one stage a colour string names: `selection-fill="#3355FF55"` is a list of one solid,
    /// built at macro time from the same colour grammar `fill=` reads.
    pub(super) solid: Path,
}
