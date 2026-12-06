// Responsibility: The scroll-timeline grammar — `timeline=` — parsed once into a `Spec` the proc
// macro checks and core resolves against a measured box.

//! Which slice of a box's travel through the viewport drives a motion.
//!
//! ```text
//! from="opacity 0 y 24" timeline="view entry 0% cover 40%"
//! ```
//!
//! The vocabulary is CSS's four *view-timeline* phases, each optionally carrying the percentage
//! into it:
//!
//! - `cover` — the whole crossing: the box's start edge meeting the viewport's end edge, through
//!   to its end edge leaving the viewport's start edge.
//! - `entry` — from that first meeting until the box is fully inside.
//! - `contain` — while the box is entirely inside the viewport.
//! - `exit` — from the box's end edge passing the viewport's start edge until its start edge
//!   follows it out.
//!
//! The percentages are the CSS ones: a fraction *of the named phase*, not of the whole crossing.
//! A percentage may be left out, and the default is the one that makes the words an author must
//! write the words that carry meaning — a start edge means its phase's beginning, an end edge its
//! phase's end. So `view entry` is the reveal, and `view` alone is the entire travel.
//!
//! The leading word names the *source*: `view` is the box itself crossing the viewport, and it is
//! the only one that exists. It is written rather than assumed so that a second source — a
//! scrolling ancestor, say — can be added without re-reading every declaration, and so that a
//! declaration says out loud what it is being measured against.

use super::error::{Error, Result};
use super::text;

/// The phases of a box's travel through the viewport, in the order they happen.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The whole crossing — `entry`, `contain` and `exit` as one.
    Cover,
    /// Start edge meeting the viewport's end edge, to fully inside.
    Entry,
    /// Entirely inside the viewport.
    Contain,
    /// End edge passing the viewport's start edge, to fully outside.
    Exit,
}

impl Phase {
    /// The accepted words, for an error message.
    pub const VOCABULARY: &'static str = "`cover`, `entry`, `contain` or `exit`";

    /// A phase from its word, case-insensitive.
    pub fn parse(word: &str) -> Option<Self> {
        match text::normalize(word).as_str() {
            "cover" => Some(Self::Cover),
            "entry" => Some(Self::Entry),
            "contain" => Some(Self::Contain),
            "exit" => Some(Self::Exit),
            _ => None,
        }
    }

    /// The word this phase was written as.
    pub fn word(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Entry => "entry",
            Self::Contain => "contain",
            Self::Exit => "exit",
        }
    }
}

/// One end of the band: a phase and how far into it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Edge {
    /// Which phase the edge sits in.
    pub phase: Phase,
    /// How far into that phase, in percent — `None` when the declaration named the phase alone.
    pub percent: Option<f32>,
}

impl Edge {
    /// A phase's own beginning.
    pub fn start_of(phase: Phase) -> Self {
        Self {
            phase,
            percent: Some(0.0),
        }
    }

    /// A phase's own end.
    pub fn end_of(phase: Phase) -> Self {
        Self {
            phase,
            percent: Some(100.0),
        }
    }

    /// This edge within `bounds` — the phase's own `(from, to)` along the crossing.
    ///
    /// An edge named without a percentage takes `default`, which is what lets one parser serve
    /// both ends of the band: only the caller knows whether it is reading a start or an end.
    pub fn resolve(self, bounds: (f32, f32), default: f32) -> f32 {
        let fraction = self.percent.unwrap_or(default) / 100.0;
        bounds.0 + (bounds.1 - bounds.0) * fraction
    }
}

/// A parsed timeline: the band of the crossing that drives the motion.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// Where the motion starts.
    pub start: Edge,
    /// Where it ends — the full pose.
    pub end: Edge,
}

impl Default for Spec {
    /// The whole crossing: `view cover 0% cover 100%`.
    fn default() -> Self {
        Self {
            start: Edge::start_of(Phase::Cover),
            end: Edge::end_of(Phase::Cover),
        }
    }
}

/// The source word every declaration begins with.
const SOURCE: &str = "view";

/// Parses one `timeline=` declaration.
///
/// Grammar: `view [<phase> [<percent>]] [<phase> [<percent>]]`. Whitespace separated, so a token
/// is a word and a `%` token is the argument of the phase before it.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    let Some((_, first)) = tokens.first().copied() else {
        return Err(Error::new(
            0,
            "a timeline names its source first: `view entry 0% cover 40%`",
        ));
    };
    if text::normalize(first) != SOURCE {
        return Err(Error::new(
            0,
            format!("`{first}` is not a timeline source: expected `{SOURCE}`"),
        ));
    }
    let mut at = 1;
    let start = parse_edge(&tokens, &mut at)?;
    let end = parse_edge(&tokens, &mut at)?;
    if let Some((offset, word)) = tokens.get(at).copied() {
        return Err(Error::new(
            offset,
            format!("`{word}` is past the end of the timeline: it names two edges and no more"),
        ));
    }
    Ok(match (start, end) {
        // Naming a phase names its *whole* extent, which is what makes `view entry` the reveal and
        // `view exit` the departure with no percentage in sight.
        (Some(start), None) => Spec {
            start,
            end: Edge::end_of(start.phase),
        },
        (Some(start), Some(end)) => Spec { start, end },
        (None, None) => Spec::default(),
        // Not reachable — `parse_edge` answers `None` only when the tokens ran out — but a `match`
        // that had to say *something* is better than a branch that panics, and this answer is the
        // one the words would mean if it were reachable: that phase, start to end.
        (None, Some(end)) => Spec {
            start: Edge::start_of(end.phase),
            end,
        },
    })
}

/// One optional `<phase> [<percent>]` pair, or `None` when there are no tokens left.
fn parse_edge(tokens: &[(usize, &str)], at: &mut usize) -> Result<Option<Edge>> {
    let Some((offset, word)) = tokens.get(*at).copied() else {
        return Ok(None);
    };
    let Some(phase) = Phase::parse(word) else {
        let hint = if word.ends_with('%') {
            "a percentage belongs to a phase: name one first"
        } else {
            "that is not a phase"
        };
        return Err(Error::new(
            offset,
            format!("`{word}`: {hint} — expected {}", Phase::VOCABULARY),
        ));
    };
    *at += 1;
    let mut percent = None;
    if let Some((percent_offset, token)) = tokens.get(*at).copied() {
        if let Some(bare) = token.strip_suffix('%') {
            let value = text::number(bare)
                .ok_or_else(|| Error::new(percent_offset, format!("`{token}` is not a percentage")))?;
            let value = text::finite(value, percent_offset, "a percentage")?;
            if !(0.0..=100.0).contains(&value) {
                return Err(Error::new(
                    percent_offset,
                    format!("`{value}%` is out of range: a percentage into a phase is 0 to 100"),
                ));
            }
            percent = Some(value);
            *at += 1;
        }
    }
    Ok(Some(Edge { phase, percent }))
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
