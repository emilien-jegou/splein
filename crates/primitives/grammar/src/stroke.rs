// Responsibility: The stroke grammars — the inset border and the outset ring — parsed once into a
// spec the proc macro renders and `Stroke`/`OutsetStroke` read through their own `FromStr`.

//! The two stroke grammars, in one module because they are one sentence with different tails.
//!
//! ```text
//! stroke="1 #FFFFFF14"        // width [colour]     — the inset border
//! outline="2 #6366F1 2"       // width colour [gap] — the ring drawn outside the box
//! ```
//!
//! Both read their width as a **length with a unit**, and a stroke is a *painted* property, so its bare
//! number is `px`: `stroke="1"` is one device pixel, `stroke="1pt"` is one point. The colour goes
//! through the shared colour grammar (`colour`), so `stroke="1 white"` works because `fill="white"`
//! does. Before that, `stroke` and `outline` gated the colour on a leading `#` and the same word in the
//! same box had two answers.
//!
//! The **defaults are filled here**, not by each renderer: a stroke with no colour is black (CSS's
//! initial value for `border-color`), and an outline with no gap sits on the box's edge (`gap = 0`).
//! Two consumers applying their own default is two chances to disagree, and the disagreement would
//! be invisible until someone wrote `outline="2 #fff"` and got a ring in the wrong place.

use riode_grammar::colour::{self, Spec as Colour};
use riode_grammar::error::{Error, Result};
use riode_grammar::length::{self, Bare, Measure};
use riode_grammar::text;

/// A stroke or an outset ring, as written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The band's width, with the unit it was written in.
    ///
    /// Kept unresolved rather than collapsed to a number: a `1px` rule is one *surface* pixel, which
    /// is `1 / dsf` points, and only whoever paints it knows the scale.
    pub width: Measure,
    /// The colour: the written one, or black.
    pub colour: Colour,
    /// How far outside the box the band is drawn. `ZERO` for an inset stroke.
    pub gap: Measure,
}

/// Parses `stroke=` — a width and an optional colour.
///
/// The clause tail a **path** can honour (`dash(…)`, `offset(…)`, `cap(…)`) is refused here by name,
/// with the sentence [`riode_grammar::path_stroke`] shares, because a box's stroke is a fragment stage
/// over the shape's distance field and a distance field has no length to walk. One vocabulary, two
/// answers — and neither is a silent drop.
pub fn parse(input: &str) -> Result<Spec> {
    // Before the arity check, and over every token: a clause is a *different kind* of word, not a
    // fourth one, so `1 #fff dash(4 2) offset(2)` must reach the sentence about paths rather than the
    // one about a word too many.
    refuse_clauses(input, "a stroke")?;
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
    Ok(Spec {
        width: length(width, "a width")?,
        colour: parse_colour(colour)?,
        gap: Measure::ZERO,
    })
}

/// Parses `outline=` — a width, a colour and an optional gap.
///
/// The colour is required here, where a stroke's is not: a ring with no colour is a ring nobody
/// can see, and the CSS `outline` shorthand has the same rule.
pub fn parse_outset(input: &str) -> Result<Spec> {
    refuse_clauses(input, "an outline")?;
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
            None => Measure::ZERO,
        },
    })
}

/// Refuses a path-only clause on a box paint, naming the tag that can draw it.
///
/// Shared by both entry points because the two are one sentence about a distance field; only the
/// property's name differs. The clause names come from the clause parser itself, so a word this
/// accepts and a word that refuses can never be two lists.
fn refuse_clauses(input: &str, what: &str) -> Result<()> {
    match riode_grammar::path_stroke::find_clause(input) {
        Some(token) => Err(riode_grammar::path_stroke::refusal(token, what)),
        None => Ok(()),
    }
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

/// A length token, through the one length grammar: bare is a device pixel here, `pt` overrides it.
fn length(token: Option<(usize, &str)>, expected: &str) -> Result<Measure> {
    let (_, token) = token.ok_or_else(|| Error::new(0, format!("expected {expected}")))?;
    length::parse(token, Bare::Pixels, expected)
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
