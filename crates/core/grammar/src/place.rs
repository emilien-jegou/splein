// Responsibility: The `place` grammar and the two word tables it shares with `items=` / `justify=` —
// alignment and distribution, spelled once for the attribute and for Rust.

//! The content-placement vocabulary.
//!
//! ```text
//! place="center"            // both axes
//! place="end between"       // `<cross> <main>`, CSS place-content order
//! place="stretch"           // cross only: the main axis falls back to Start
//! ```
//!
//! One value sets both axes; two are the cross axis first, as CSS's `place-content` orders them.
//! That asymmetry is the grammar's one rule and it is *why* the two tables live here together: the
//! single-value form has to look a word up in both.
//!
//! The words are physical and logical at once — `left`/`before` mean `Start`, `bottom`/`after` mean
//! `End` — because a container that flows downwards and one that flows rightwards both read a
//! stylesheet, and the axis a word belongs to is resolved by the layout pass, not here.
//!
//! Three copies of these tables existed before this module: the macro's `place=` pair, and
//! `parse_alignment`/`parse_justify` in core. They agreed, which is luck rather than design, so the
//! tables live here and both readers call them.

use super::error::{Error, Result};
use super::text;

/// The cross-axis alignment (`items=`), CSS `align-items`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alignment {
    /// The start edge of the cross axis.
    Start,
    /// The middle of the cross axis.
    Center,
    /// The end edge.
    End,
    /// Fill the cross axis.
    Stretch,
    /// The first typographic baseline of the box's content.
    ///
    /// Not a position on the box: a baseline is *inside* the content, at a distance only the content
    /// knows (a 24 px run and a 14 px run have different ones). That is why this is the one cross-axis
    /// word the layout cannot resolve from sizes alone, and why it needs the leaf's metrics.
    Baseline,
    /// The last typographic baseline, for a box whose content wraps: a two-line title sits on its
    /// *last* line's baseline beside a one-line caption.
    BaselineLast,
}

/// The main-axis distribution (`justify=` / `content=`), CSS `justify-content`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Distribution {
    /// Packed at the start.
    Start,
    /// Packed at the centre.
    Center,
    /// Packed at the end.
    End,
    /// Even gaps between the children, none at the ends.
    SpaceBetween,
    /// Even gaps between and around.
    Around,
    /// Even gaps everywhere, including the ends.
    Evenly,
}

/// A parsed placement: one value per axis.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The cross axis.
    pub items: Alignment,
    /// The main axis.
    pub justify: Distribution,
}

/// Parses a `place=` value: one word for both axes, or `<cross> <main>`.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    let words = text::tokens(raw, &[]);
    match words.as_slice() {
        [] => Err(Error::new(
            0,
            "expected a placement: a cross word (`start`, `center`, `end`, `stretch`, `baseline`), \
             or two",
        )),
        [(_, one)] => {
            let items = alignment(one).ok_or_else(|| {
                Error::new(
                    raw.find(one).unwrap_or(0),
                    format!(
                        "`{one}` is not a cross-axis value: write `start`, `center`, `end`, \
                         `stretch`, or `baseline` — the main axis takes a distribution word as the \
                         second value"
                    ),
                )
            })?;
            // A cross-only word (`stretch`) carries no main-axis meaning; `Start` is the fallback
            // the `items=`/`justify=` pair had, and it is the one that leaves the axis alone.
            let justify = distribution(one).unwrap_or(Distribution::Start);
            Ok(Spec { items, justify })
        }
        [(cross_at, cross), (main_at, main)] => {
            let items = alignment(cross).ok_or_else(|| {
                Error::new(
                    raw.find(cross).unwrap_or(*cross_at),
                    format!(
                        "`{cross}` is not a cross-axis value: write `start`, `center`, `end`, \
                         `stretch`, or `baseline`"
                    ),
                )
            })?;
            let justify = distribution(main).ok_or_else(|| {
                Error::new(
                    raw.find(main).unwrap_or(*main_at),
                    format!(
                        "`{main}` is not a main-axis value: write `start`, `center`, `end`, \
                         `between`, `around`, or `evenly`"
                    ),
                )
            })?;
            Ok(Spec { items, justify })
        }
        [(at, extra), ..] => Err(Error::new(
            *at + raw.find(extra).unwrap_or(0),
            format!("`{extra}` is one word too many: `place` takes one value or two"),
        )),
    }
}

/// Every word `alignment` reads, in the order a reader should learn them.
///
/// The canonical spellings only: `left`, `top` and `before` are aliases of `start`, and an editor that
/// offered all of them would suggest nine words where the vocabulary has six meanings.
pub const ALIGNMENTS: &[&str] = &[
    "start",
    "center",
    "end",
    "stretch",
    "baseline",
    "baseline(last)",
];

/// Every word `distribution` reads, canonical spellings: the `space-` forms are CSS's aliases.
pub const DISTRIBUTIONS: &[&str] = &["start", "center", "end", "between", "around", "evenly"];

/// The cross-axis word table: `items=`, `self-align=`, and `place=`'s first value.
///
/// `baseline(last)` is one word with an argument, the same shape `fit(min)` and `clamp(…)` have: the
/// parenthesis picks *which* baseline, and the unparenthesised word is the first one.
pub fn alignment(word: &str) -> Option<Alignment> {
    match text::normalize(word).as_str() {
        "start" | "left" | "top" | "before" => Some(Alignment::Start),
        "center" | "middle" => Some(Alignment::Center),
        "end" | "right" | "bottom" | "after" => Some(Alignment::End),
        "stretch" => Some(Alignment::Stretch),
        "baseline" => Some(Alignment::Baseline),
        "baseline(last)" => Some(Alignment::BaselineLast),
        _ => None,
    }
}

/// The main-axis word table: `justify=` / `content=`, and `place=`'s second value.
///
/// The `space-between` spellings are CSS's; the bare `between` is the short one the DSL has always
/// accepted.
pub fn distribution(word: &str) -> Option<Distribution> {
    match text::normalize(word).as_str() {
        "start" | "left" | "top" | "before" => Some(Distribution::Start),
        "center" | "middle" => Some(Distribution::Center),
        "end" | "right" | "bottom" | "after" => Some(Distribution::End),
        "between" | "space-between" => Some(Distribution::SpaceBetween),
        "around" | "space-around" => Some(Distribution::Around),
        "evenly" | "space-evenly" => Some(Distribution::Evenly),
        _ => None,
    }
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
