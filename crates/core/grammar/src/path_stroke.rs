// Responsibility: The path-stroke grammar — a width, a colour and the clause tail (dashes, phase,
// caps, joins) that only a drawn path can honour, parsed once for the `FromStr` door and the macro.

//! `stroke=` is one spelling with two backends, and this is the half a **path** can honour:
//!
//! ```text
//! stroke="1 #fff"                      // solid — today's spelling, unchanged
//! stroke="1 #fff dash(4 2)"            // four painted, two skipped
//! stroke="1 #fff dash(4 2) offset(2)"  // phase, SVG's stroke-dashoffset
//! stroke="1 #fff cap(round)"           // butt (default) | round | square
//! stroke="1 #fff join(round)"          // miter (default) | round | bevel
//! stroke="1 #fff dash(1 2) cap(round)" // a dotted rule, and the only honest spelling of one
//! ```
//!
//! **A box's stroke cannot dash** and says so: the inset border is a fragment stage over the shape's
//! signed distance field, and a distance field has no arc length to walk
//! (`roadmap/stroke.md`). So the clauses are parsed *here*, once, and the box grammar refuses them by
//! name with a sentence pointing at the tag that can draw them — one vocabulary, two answers, and
//! neither is a silent drop.
//!
//! Why this module is in `riode-grammar` and not in `riode-primitives-grammar` beside the border: the
//! split rule is the value type's owner. This parses into `PathStroke`, which is core's
//! (`foundation/path`), so core's own `From<&str>` reads it — which is exactly the drift the stroke
//! family had, where `<vec stroke="1 #fff dash(4 2)">` was parsed by a hand-rolled two-word splitter
//! in core and dropped the dash on the floor.

use super::colour::{self, Spec as Colour};
use super::error::{Error, Result};
use super::length::{self, Bare, Measure};
use super::text;

/// The end of a stroke at the two ends of an open subpath.
///
/// A cap only exists on an open contour: a closed one has no ends, so the style is ignored there —
/// which is what SVG does, and it is why a rectangle's outline looks the same with any cap.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    /// The ribbon stops exactly at the endpoint — the default, and what a border wants.
    #[default]
    Butt,
    /// A half-disc past the endpoint, so the end is round. With `dash(1 2)` this is what makes a dot.
    Round,
    /// A half-square past the endpoint: the same length as the round cap, with square corners.
    Square,
}

impl Cap {
    /// The word the grammar takes, for messages.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Butt => "butt",
            Self::Round => "round",
            Self::Square => "square",
        }
    }
}

/// How a stroke turns a corner.
///
/// A join exists at every interior vertex of a polyline, and the three styles differ in what fills the
/// wedge *outside* the turn: the mitre runs the two offset edges on until they meet (which spikes on a
/// sharp corner), the bevel cuts straight across, and the round sweeps an arc. Vendored icon sets write
/// `stroke-linejoin="round"` almost without exception — a mitred corner is the visible difference
/// between a vendor's mark and a copy of it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Join {
    /// The two offset lines extended to where they meet — the default, and SVG's.
    #[default]
    Miter,
    /// An arc around the vertex, at half the stroke's width.
    Round,
    /// A straight cut across the wedge, so a corner is a corner.
    Bevel,
}

impl Join {
    /// The word the grammar takes, for messages.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Miter => "miter",
            Self::Round => "round",
            Self::Bevel => "bevel",
        }
    }
}

/// A stroke as written, with the unit still on it.
///
/// The width and the phase keep their `Measure` because a `1px` rule is one *surface* pixel and only
/// whoever paints it knows the scale; the dash lengths are in path units, which are already the
/// path's own space.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    pub width: Measure,
    pub colour: Colour,
    /// Alternating on/off lengths; spans past `dash_len` are ignored.
    pub dash: [f32; 4],
    /// How many of `dash`'s spans are live; zero is a solid stroke.
    pub dash_len: u8,
    /// Where the pattern starts, as a distance into it.
    pub offset: Measure,
    pub cap: Cap,
    pub join: Join,
}

impl Spec {
    /// The live pattern, empty for a solid stroke.
    pub fn pattern(&self) -> &[f32] {
        &self.dash[..usize::from(self.dash_len.min(4))]
    }
}

/// Every clause the tail takes, in the order the refusal lists them.
///
/// One list, read by both consumers: this module parses them, and the box grammar uses it to say which
/// words exist rather than repeating them in its own error text.
pub const CLAUSES: &[&str] = &["dash", "offset", "cap", "join"];

/// A clause token's name, when it is one: `dash(4 2)` → `Some("dash")`.
///
/// A `name(...)` shape whose name is not in [`CLAUSES`] is *not* a clause — it is a word the grammar
/// has no reading for, and the caller reports it as such.
pub fn clause(token: &str) -> Option<&'static str> {
    CLAUSES
        .iter()
        .copied()
        .find(|name| text::call(token, name).is_some())
}

/// The first clause token in `input`, whole — `1 #fff dash(4 2)` → `Some("dash(4 2)")`.
///
/// The scan a consumer runs when it cannot honour clauses at all: it looks for one *before* it counts
/// words, because a clause is a different kind of word rather than a fourth one. Parenthesised, so the
/// token does not come back as `dash(4`.
pub fn find_clause(input: &str) -> Option<&str> {
    tokens(input)
        .into_iter()
        .map(|(_, token)| token)
        .find(|token| clause(token).is_some())
}

/// The sentence every consumer uses for a clause on a property that cannot honour it.
///
/// `what` names the property in the author's words (`a stroke`, `an outline`), so the message can say
/// which one was wrong without this module knowing any property's name.
pub fn refusal(token: &str, what: &str) -> Error {
    Error::new(
        0,
        format!(
            "`{token}` draws a line a box cannot: {what} on a box is a distance field, which has no \
             length to walk — write the ring or the rule as a `<vec>` path, where `dash(4 2)`, \
             `offset(2)`, `cap(round)` and `join(round)` are drawn by the ribbon tessellator. A \
             dotted rule is `dash(1 2) cap(round)`, and a vendored icon's corners are `join(round)`"
        ),
    )
}

/// Parses a path stroke: `<width> [colour] [clauses…]`.
///
/// A missing colour is black, the same default the inset border has — one rule for the two spellings
/// rather than "a box stroke may omit it and a path stroke may not", which was true before this
/// module existed and was invisible until somebody wrote `stroke="2"` on a `<vec>` and got a hairline.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    let found = tokens(raw);
    let Some((_, width)) = found.first().copied() else {
        return Err(Error::new(
            0,
            "expected a stroke: `<width> [colour] [dash(…)] [offset(…)] [cap(…)]`, e.g. `1 #fff`",
        ));
    };
    let mut spec = Spec {
        width: length::parse(width, Bare::Pixels, "a width")?,
        colour: Colour::Named(colour::Named::Black),
        dash: [0.0; 4],
        dash_len: 0,
        offset: Measure::ZERO,
        cap: Cap::Butt,
        join: Join::Miter,
    };
    let mut colour_seen = false;
    for (at, token) in found.into_iter().skip(1) {
        if let Some(name) = clause(token) {
            let argument = text::call(token, name).unwrap_or("").trim();
            match name {
                "dash" => dash(&mut spec, argument, at)?,
                "offset" => {
                    spec.offset = length::parse(argument, Bare::Pixels, "a dash offset")?;
                }
                "cap" => spec.cap = cap(argument, at)?,
                _ => spec.join = join(argument, at)?,
            }
            continue;
        }
        if !colour_seen {
            spec.colour = colour::parse(token).map_err(|error| {
                Error::new(at, format!("`{token}` is not a colour: {error} "))
            })?;
            colour_seen = true;
            continue;
        }
        return Err(Error::new(
            at,
            format!(
                "`{token}` is one word too many: a stroke is `<width> [colour] [dash(…)] \
                 [offset(…)] [cap(…)]`"
            ),
        ));
    }
    Ok(spec)
}

/// The dash lengths: one to four finite numbers, all positive.
///
/// A zero-length span is refused rather than dropped: `dash(0 4)` is a stroke that paints nothing, and
/// the author meant one of the two numbers differently.
fn dash(spec: &mut Spec, argument: &str, at: usize) -> Result<()> {
    let lengths = text::tokens(argument, &[',']);
    if lengths.is_empty() || lengths.len() > 4 {
        return Err(Error::new(
            at,
            format!(
                "`dash({argument})` takes one to four lengths, e.g. `dash(4 2)`; write \
                 `dash(1 2) cap(round)` for a dotted rule"
            ),
        ));
    }
    for (index, (_, token)) in lengths.iter().enumerate() {
        let value = text::number(token).ok_or_else(|| {
            Error::new(
                at,
                format!("`{token}` is not a dash length: a dash is a number of path units"),
            )
        })?;
        if value.get() <= 0.0 {
            return Err(Error::new(
                at,
                format!(
                    "`{token}` is not a dash length: every span is positive, because a zero-length \
                     span is a stroke that paints nothing"
                ),
            ));
        }
        spec.dash[index] = value.get();
    }
    spec.dash_len = u8::try_from(lengths.len()).unwrap_or(4);
    Ok(())
}

fn cap(argument: &str, at: usize) -> Result<Cap> {
    match text::normalize(argument).as_str() {
        "" | "butt" => Ok(Cap::Butt),
        "round" => Ok(Cap::Round),
        "square" => Ok(Cap::Square),
        _ => Err(Error::new(
            at,
            format!("`{argument}` is not a cap: the caps are `butt`, `round` and `square`"),
        )),
    }
}

fn join(argument: &str, at: usize) -> Result<Join> {
    match text::normalize(argument).as_str() {
        "" | "miter" => Ok(Join::Miter),
        "round" => Ok(Join::Round),
        "bevel" => Ok(Join::Bevel),
        _ => Err(Error::new(
            at,
            format!("`{argument}` is not a join: the joins are `miter`, `round` and `bevel`"),
        )),
    }
}

/// The value's tokens, with a parenthesised group kept whole.
///
/// [`text::tokens`] splits on whitespace, which would cut `dash(4 2)` in half. The kit is deliberately
/// left alone: the other grammars that take an argument (`min(100%, 600)`, `clamp(120, fill, 300)`)
/// read it with [`text::call`] from the whole value, so this is the first grammar that has to tokenise
/// *around* a call, and one local reader is cheaper than a second meaning for the kit's tokenizer.
fn tokens(input: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    let mut depth = 0usize;
    for (at, found) in input.char_indices() {
        match found {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let boundary = depth == 0 && found.is_whitespace();
        match (boundary, start) {
            (true, Some(from)) => {
                out.push((from, &input[from..at]));
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push((from, &input[from..]));
    }
    out
}

#[cfg(test)]
#[path = "path_stroke_tests.rs"]
mod tests;
