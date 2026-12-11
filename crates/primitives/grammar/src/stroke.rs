// Responsibility: The stroke grammars — the inset border and the outset ring — parsed once into a
// spec the proc macro renders and `Stroke`/`OutsetStroke` read through their own `FromStr`.

//! The two stroke grammars, in one module because they are one sentence with different tails.
//!
//! ```text
//! stroke="1 #FFFFFF14"        // width [colour]     — the inset border
//! outline="2 #6366F1 2"       // width colour [gap] — the ring drawn outside the box
//! ```
//!
//! Both read their width as a length (`px` optional, like every other length in the DSL) and their
//! colour through the shared colour grammar (`colour`), so `stroke="1 white"` works because
//! `fill="white"` does. Before that, `stroke` and `outline` gated the colour on a leading `#` and the
//! same word in the same box had two answers.
//!
//! The **defaults are filled here**, not by each renderer: a stroke with no colour is black (CSS's
//! initial value for `border-color`), and an outline with no gap sits on the box's edge (`gap = 0`).
//! Two consumers applying their own default is two chances to disagree, and the disagreement would
//! be invisible until someone wrote `outline="2 #fff"` and got a ring in the wrong place.

use riode_grammar::colour::{self, Spec as Colour};
use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::Finite;

/// A stroke or an outset ring, as written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The band's width in logical px.
    pub width: f32,
    /// The colour: the written one, or black.
    pub colour: Colour,
    /// How far outside the box the band is drawn. Always `0` for an inset stroke.
    pub gap: f32,
}

/// Parses `stroke=` — a width and an optional colour.
pub fn parse(input: &str) -> Result<Spec> {
    let (width, colour, extra) = words(input, "stroke")?;
    if let Some((at, token)) = extra {
        return Err(Error::new(
            at,
            format!(
                "`{token}` is one word too many: a stroke is `<width> [colour]`, e.g. `1 white` \
                 — for a ring outside the box write `outline`"
            ),
        ));
    }
    let width = length(width, "a width")?;
    Ok(Spec {
        width,
        colour: parse_colour(colour)?,
        gap: 0.0,
    })
}

/// Parses `outline=` — a width, a colour and an optional gap.
///
/// The colour is required here, where a stroke's is not: a ring with no colour is a ring nobody
/// can see, and the CSS `outline` shorthand has the same rule.
pub fn parse_outset(input: &str) -> Result<Spec> {
    let (width, colour, gap) = words(input, "outline")?;
    let Some(colour) = colour else {
        return Err(Error::new(
            0,
            "expected an outline: `<width> <colour> [gap]`, e.g. `2 #6366F1 2`",
        ));
    };
    Ok(Spec {
        width: length(width, "a width")?,
        colour: parse_colour(Some(colour))?,
        gap: match gap {
            Some(gap) => length(Some(gap), "a gap")?,
            None => 0.0,
        },
    })
}

/// The three token positions both grammars share: width, colour, and whatever follows.
///
/// A missing position is `None` rather than a parse error so each entry point can decide which
/// omissions it allows.
type Tokens<'a> = (
    Option<(usize, &'a str)>,
    Option<(usize, &'a str)>,
    Option<(usize, &'a str)>,
);

fn words<'a>(input: &'a str, grammar: &str) -> Result<Tokens<'a>> {
    let raw = input.trim();
    let found = text::tokens(raw, &[',']);
    if found.is_empty() {
        return Err(Error::new(0, format!("expected {grammar} values, and got nothing")));
    }
    if found.len() > 3 {
        return Err(Error::new(
            found[3].0,
            format!("`{}` is one word too many: {grammar} takes at most three", found[3].1),
        ));
    }
    Ok((
        found.first().copied(),
        found.get(1).copied(),
        found.get(2).copied(),
    ))
}

/// A length token: a number, `px` optional.
fn length(token: Option<(usize, &str)>, expected: &str) -> Result<f32> {
    let (at, token) = token.ok_or_else(|| Error::new(0, format!("expected {expected}")))?;
    let bare = token.strip_suffix("px").unwrap_or(token).trim();
    text::number(bare)
        .map(Finite::get)
        .ok_or_else(|| Error::new(at, format!("`{token}` is not {expected}")))
}

/// The colour token, through the one colour grammar. `None` is black.
fn parse_colour(token: Option<(usize, &str)>) -> Result<Colour> {
    match token {
        Some((at, token)) => colour::parse(token).map_err(|error| {
            Error::new(at, format!("`{token}` is not a colour: {}", error.message()))
        }),
        None => Ok(Colour::Named(colour::Named::Black)),
    }
}

#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;
