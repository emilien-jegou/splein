// Responsibility: Models property-supplied literal grammar declarations.

use proc_macro2::TokenStream as TokenStream2;
use syn::{Expr, LitStr, Path};

/// A property's value as it was written: a string the grammar reads, or tokens.
///
/// Two props take both — a box spacing and a gap — because the same idea has a list spelling
/// (`p="8pt 16pt"`) and a tuple spelling (`p=(8, 16)`), and the tuple is why this cannot simply be a
/// literal: `_` is a word, not Rust's `Expr::Infer`.
pub(super) enum Value {
    /// A string literal: the grammar's own text.
    Text(LitStr),
    /// Tokens, as written — read by the tuple grammar, and passed through untouched when they are
    /// not a tuple.
    Tokens(TokenStream2),
}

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
        value: Value,
    },
    Length {
        prop: LitStr,
        value: LitStr,
    },
    /// One side or axis of a box spacing, in any unit it accepts: `pl="10%"`, `px="2px"`, `pt=8`.
    ///
    /// A side is not the box (`p="10pt 8pt"`) and not a bare distance: it lowers to an
    /// `Inset` — points, device pixels, or a share of the containing block — and the setter puts it in
    /// the one slot the property names.
    BoxSide {
        prop: LitStr,
        value: LitStr,
    },
    /// `Length` — points or device pixels, unit kept — for a property that resolves at style→geometry
    /// and takes no share: a gap axis today, a radius and a bound once the same door reaches them.
    LengthValue {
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
        value: Value,
    },
    /// The `cols=`/`rows=` vocabulary: a count, an explicit track list, or a `repeat`.
    ///
    /// Lowered to `foundation::TrackList` here rather than through `From<&str>`, so a wrong
    /// spelling is a compile error and not a panic at startup.
    Track {
        prop: LitStr,
        value: LitStr,
    },
    /// The `auto-rows=`/`auto-cols=` vocabulary: exactly one track, the size of every track past
    /// the stated list.
    ///
    /// The same tokens as [`Grammar::Track`] and a different *shape*, which is why it is a grammar of
    /// its own rather than a flag: a list states a structure and this states a size, so the refusal
    /// (`160 | 80`, `repeat(2, 160)`) is a parse error at the literal.
    TrackOne {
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
    /// The `span=` coordinate: `(columns, rows)`, physical and both stated.
    ///
    /// The value is a token stream, not a literal — the one grammar here whose meaning is in the
    /// parentheses rather than in a string — so this is the only [`Grammar`] a value with no quotes
    /// can reach.
    Span {
        prop: LitStr,
        value: TokenStream2,
    },
    /// The `at=` coordinate: `(column, row)`, either side `_` for "placement chooses".
    At {
        prop: LitStr,
        value: TokenStream2,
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

/// A number and the unit suffixes it may state.
///
/// A number with *no* suffix is legal exactly when the list declares the empty suffix (`"" => …`), so
/// "a bare number means this" and "a bare number means nothing" are one table read one way. `lh` and
/// `ls` declare no empty suffix: `lh="1.5"` was the multiplier and a multiplier is spelled `150%` now.
pub(super) struct NumericUnitSyntax {
    pub(super) prop: LitStr,
    pub(super) help: LitStr,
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
