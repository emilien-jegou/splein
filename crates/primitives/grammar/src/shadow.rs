// Responsibility: The box-shadow grammar — `none`, Material's elevation, and the layered CSS form —
// parsed once into a `Spec` the proc macro renders and `Shadow::from_str` reads.

//! The CSS `box-shadow` grammar, with the two additions this stage has.
//!
//! ```text
//! shadow="none"
//! shadow="4"                                  // Material elevation: one dial, no unit
//! shadow="inset 0pt 1pt 1pt #ffffff1a"
//! shadow="0pt 2pt 4pt #00000033, 0pt 8pt 24pt"          // a stack
//! ```
//!
//! A layer is `x y blur [spread] [color]` — three to five whitespace-separated tokens, each length
//! stating `pt` (a shadow is laid out, so `px` is refused). The one-number elevation form is a
//! *dial* rather than a distance, so it takes no unit; it is the only place a bare number means
//! something here. A fourth token is a *spread* when it reads as a length and the
//! *colour* when it does not, which is the only ambiguity CSS itself has, resolved the same way.
//! `inset` may lead any layer and may be written once.
//!
//! Two limits are the stage's, not CSS's, and they are refused here rather than left to each
//! caller: a shadow carries **one colour**, so only the first layer names one, and only the first
//! layer carries a spread — the box stage layers the falloff, not the box.
//!
//! The colour is a *token*, not a value: this crate names no type of either consumer, so a colour
//! reaches `Color` on the consumer's side. That is also why the mirror image of this grammar used
//! to disagree with it: the parser on the Rust side split on commas *and* whitespace, so a stack
//! could not survive both. One parser now.

use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::Finite;

/// One layer of a shadow stack, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Horizontal offset in logical points.
    pub x: f32,
    /// Vertical offset.
    pub y: f32,
    /// Blur radius.
    pub blur: f32,
    /// Spread, when the layer's fourth token read as a length.
    pub spread: Option<f32>,
    /// The colour token verbatim — `#00000060`, a named colour — for the consumer to resolve.
    pub color: Option<String>,
}

/// A parsed shadow declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum Spec {
    /// `none` — the identity, no shadow at all.
    None,
    /// Material's one-number form. `4` is an elevation, not an x offset.
    Elevation(f32),
    /// The CSS form: one or more layers, drawn as one shadow.
    Layers {
        /// Whether the whole shadow is drawn inside the box.
        inset: bool,
        /// The layers, first one carrying the colour and the spread.
        layers: Vec<Layer>,
    },
}

/// Parses one `shadow=` declaration.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(
            0,
            "a shadow needs at least a length: `0pt 8pt 24pt #00000060`, an elevation `4`, or `none`",
        ));
    }
    if text::normalize(raw) == "none" {
        return Ok(Spec::None);
    }
    // The elevation form is one number and nothing else; a comma means a stack.
    if !raw.contains(',') {
        if let Some(elevation) = text::number(raw).map(Finite::get) {
            return Ok(Spec::Elevation(elevation));
        }
    }
    let mut inset = false;
    let mut layers: Vec<Layer> = Vec::new();
    let mut at = 0usize;
    for (index, piece) in raw.split(',').enumerate() {
        let offset = at;
        at += piece.len() + 1;
        let trimmed = piece.trim();
        if trimmed.is_empty() {
            return Err(Error::new(offset, "an empty shadow layer"));
        }
        // `inset` may lead a layer, or sit anywhere else in it — CSS allows both, and the word does
        // not mean anything different for the position. Removed here so the layer parser sees only
        // its lengths and its colour.
        let tokens = text::tokens(trimmed, &[]);
        let mut body = Vec::with_capacity(tokens.len());
        for token in tokens {
            if text::normalize(token.1) == "inset" {
                if inset {
                    return Err(Error::new(offset, "`inset` is stated twice"));
                }
                inset = true;
                continue;
            }
            body.push(token);
        }
        let layer = parse_layer(&body, offset, index)?;
        layers.push(layer);
    }
    if layers.is_empty() {
        return Err(Error::new(0, "a shadow needs at least one layer"));
    }
    Ok(Spec::Layers { inset, layers })
}

/// One layer's `x y blur [spread] [color]`.
fn parse_layer(tokens: &[(usize, &str)], at: usize, index: usize) -> Result<Layer> {
    let (Some(x), Some(y), Some(blur)) = (tokens.first(), tokens.get(1), tokens.get(2)) else {
        return Err(Error::new(
            at,
            "a shadow layer is `x y blur [spread] [color]` — three tokens at least",
        ));
    };
    let mut layer = Layer {
        x: length(*x)?,
        y: length(*y)?,
        blur: length(*blur)?,
        spread: None,
        color: None,
    };
    match tokens.len() {
        3 => {}
        4 => {
            let (offset, fourth) = tokens[3];
            match length((offset, fourth)) {
                Ok(spread) => layer.spread = Some(spread),
                // Not a length, so CSS says it is the colour — and it has to *be* one, or the
                // literal is refused here instead of degrading to the fallback colour at run
                // time. `#00000` used to pass this branch because the test was "not a number".
                Err(_) => layer.color = Some(colour_token(offset, fourth)?),
            }
        }
        5 => {
            layer.spread = Some(length(tokens[3])?);
            let (offset, color) = tokens[4];
            layer.color = Some(colour_token(offset, color)?);
        }
        _ => {
            return Err(Error::new(
                at,
                "a shadow layer takes at most five tokens: `x y blur spread color`",
            ))
        }
    }
    // The stage's two limits. Refused here because they are facts about this engine's shadow, not
    // about the grammar — and because two callers refusing them is two implementations of the rule.
    if index > 0 {
        if layer.color.is_some() {
            return Err(Error::new(
                at,
                format!(
                    "layer {index} carries a colour — one shadow per node, one colour per shadow; \
                     write the colour on the first layer"
                ),
            ));
        }
        if layer.spread.is_some() {
            return Err(Error::new(
                at,
                format!(
                    "layer {index} carries a spread — the stage layers the falloff only; write \
                     the spread on the first layer"
                ),
            ));
        }
    }
    Ok(layer)
}

/// A length token: an offset, a blur, a spread — all laid out, so a written one states `pt`, and a
/// device unit is refused with the same sentence every layout grammar gives.
fn length((offset, token): (usize, &str)) -> Result<f32> {
    match riode_grammar::length::laid_out(token) {
        Ok(points) => Ok(points),
        Err(
            error @ (riode_grammar::length::MeasureError::NoUnit
            | riode_grammar::length::MeasureError::DeviceUnitOnLayout),
        ) => Err(riode_grammar::length::refusal(
            error,
            token,
            "a shadow offset",
        )),
        Err(_) => Err(Error::new(
            offset,
            format!("`{token}` is not a length: write points, e.g. `8pt`"),
        )),
    }
}

/// A colour token, validated by the colour grammar in this same crate and carried verbatim.
///
/// The token is not a value here — this module names no `Color`, and both consumers render it
/// themselves. It is still checked, because "a colour is whatever is not a length" let `#00000`
/// through to a run-time fallback: the shadow then silently differed from the literal, which is
/// the failure mode the whole grammar layer exists to remove.
fn colour_token(offset: usize, token: &str) -> Result<String> {
    match riode_grammar::colour::parse(token) {
        Ok(_) => Ok(token.to_string()),
        // The colour grammar's sentence already names the token and the vocabulary, so it is
        // carried as-is; re-wrapping it would say "is not a colour" twice.
        Err(error) => Err(Error::new(offset, error.message())),
    }
}

#[cfg(test)]
#[path = "shadow_grammar_tests.rs"]
mod tests;
