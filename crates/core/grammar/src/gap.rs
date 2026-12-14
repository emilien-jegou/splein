// Responsibility: The gap grammar — one value for both axes, or a main/cross pair — parsed once
// for the `gap=` attribute and for `Gap::from`.

//! `gap="8pt"` sets both axes; `gap="8pt 16pt"` is CSS's pair — rows first, then columns — in every
//! container, whatever direction its children flow in.
//!
//! One implementation because the two consumers used to disagree: the compiler
//! path stripped a `px` suffix off both tokens and refused a third, while
//! `Gap::from` split on exactly one space, accepted `px` only on the
//! single-value form, and *panicked* on anything else — so `gap="8px 16px"`
//! compiled and took the app down at startup.
//!
//! Each token is a length with its unit kept: `8pt` is a layout distance and `8px` is a device one,
//! resolved at style→geometry against the surface's scale — the same rule every other arranged length
//! follows (`length::share`). A *share* is still refused by name: a gap is the space between children,
//! so the box it would be a share of is the container's own, and that is a decision nobody has made.

use super::error::{Error, Result};
use super::length;
use super::text;

/// A parsed gap: one value for both axes, or CSS's pair.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The gap between rows, as written.
    pub vertical: length::Measure,
    /// The gap between columns; `None` means "the same as vertical", the one-value form.
    pub horizontal: Option<length::Measure>,
}

/// Parses one gap value.
///
/// Each token goes through the one length grammar, so the two consumers cannot accept different
/// units either.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    let number = |at: usize, token: &str| -> Result<length::Measure> {
        // `_` is a padding's word, not a gap's: a gap has two values and both of them are distances.
        if token == super::box_spacing::UNSTATED {
            return Err(Error::new(
                at,
                "a gap is a distance between rows and between columns, so both of its values are \
                 written — `_` is a box's word: write `p=(8pt, _, _, 36pt)` where four sides belong",
            ));
        }
        // A share is refused rather than guessed at: the only box a gap could be a share of is the
        // container's own, and CSS does not define a percentage gap either.
        if token.trim().ends_with('%') {
            return Err(Error::new(
                at,
                "a gap takes `pt` or `px`, not a share: it is the space between children, so the box \
                 a share would be of is the container's own — state the distance in `pt`",
            ));
        }
        length::parse(token, length::Bare::Stated, "a gap")
            .map_err(|error| Error::new(at, error.message().to_owned()))
    };
    let Some((first_at, first)) = tokens.first().copied() else {
        return Err(Error::new(
            0,
            "a gap needs a value: a number, or a pair `\"8 16\"` (main first)",
        ));
    };
    let vertical = number(first_at, first)?;
    let horizontal = match tokens.get(1).copied() {
        None => None,
        Some((at, token)) => {
            if tokens.len() > 2 {
                return Err(Error::new(
                    at,
                    "a gap is one value or two — rows first, then columns",
                ));
            }
            Some(number(at, token)?)
        }
    };
    Ok(Spec {
        vertical,
        horizontal,
    })
}

#[cfg(test)]
#[path = "gap_tests.rs"]
mod tests;
