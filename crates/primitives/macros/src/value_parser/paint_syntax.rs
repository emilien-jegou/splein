// Responsibility: Parses the paint-family literal grammar declarations —
// shadow, outline, and the paint value (colour grammar plus `linear-gradient`).

use super::model::Grammar;
use syn::parse::ParseStream;
use syn::{LitStr, Path, Token};

/// `shadow { <prop> ; <value> }`
pub(super) fn parse_shadow(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Shadow { prop, value })
}

/// `glyph_shadow { <prop> ; <value> }` — the same string grammar `shadow=`
/// takes, lowered to the engine's glyph-run shadow payload instead of the box
/// stage's `ShadowProp`.
pub(super) fn parse_glyph_shadow(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::GlyphShadow { prop, value })
}

/// `transition { <prop> ; <value> }` — the timing grammar, same shape as
/// shadow: a prop name, then the literal the author wrote.
pub(super) fn parse_transition(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Transition { prop, value })
}

/// `phases { <prop> ; <value> }` — the `exit=`/`enter=` grammar, same shape as
/// shadow.
pub(super) fn parse_phases(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Phases { prop, value })
}

/// `timeline { <prop> ; <value> }` — the scroll-timeline band, same shape as `phases`.
pub(super) fn parse_timeline(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Timeline { prop, value })
}

/// `filter { <prop> ; <value> }` — same shape as shadow.
pub(super) fn parse_filter(content: ParseStream<'_>) -> syn::Result<Grammar> {
    parse_shadow(content).map(|grammar| match grammar {
        Grammar::Shadow { prop, value } => Grammar::Filter { prop, value },
        _ => unreachable!("parse_shadow only builds Shadow"),
    })
}

/// `outline { <prop> ; <value> }` — same shape as shadow.
pub(super) fn parse_outline(content: ParseStream<'_>) -> syn::Result<Grammar> {
    parse_shadow(content).map(|grammar| match grammar {
        Grammar::Shadow { prop, value } => Grammar::Outline { prop, value },
        _ => unreachable!("parse_shadow only builds Shadow"),
    })
}

/// `stroke { <prop> ; <value> }` — same shape as shadow.
pub(super) fn parse_stroke(content: ParseStream<'_>) -> syn::Result<Grammar> {
    parse_shadow(content).map(|grammar| match grammar {
        Grammar::Shadow { prop, value } => Grammar::Stroke { prop, value },
        _ => unreachable!("parse_shadow only builds Shadow"),
    })
}

/// `paint { <prop>, <hex>, <rgba>, <gradient_ctor>, <named…> ; <value> }` —
/// the colour grammar's declaration with one gradient constructor added.
pub(super) fn parse_paint(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    let hex: Path = content.parse()?;
    content.parse::<Token![,]>()?;
    let rgba: Path = content.parse()?;
    content.parse::<Token![,]>()?;
    let gradient_ctor: Path = content.parse()?;
    content.parse::<Token![,]>()?;
    let mut named = Vec::new();
    while content.peek(LitStr) {
        let name: LitStr = content.parse()?;
        content.parse::<Token![=>]>()?;
        let value = content.parse()?;
        named.push((name, value));
        if content.peek(Token![,]) {
            content.parse::<Token![,]>()?;
        }
    }
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Paint {
        prop,
        hex,
        rgba,
        gradient_ctor,
        named,
        value,
    })
}
