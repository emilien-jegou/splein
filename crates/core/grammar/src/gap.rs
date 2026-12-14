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
//! A gap is *laid out*, so each token is a length in points: `8` and `8pt` are the same gap and
//! `8px` is refused, for the reason [`length::layout`] states.

use super::error::{Error, Result};
use super::length;
use super::text;

/// A parsed gap: one value for both axes, or CSS's pair.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The gap between rows, in logical points.
    pub vertical: f32,
    /// The gap between columns; `None` means "the same as vertical", the one-value form.
    pub horizontal: Option<f32>,
}

/// Parses one gap value.
///
/// Each token goes through the one length grammar, so the two consumers cannot accept different
/// units either.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    let number = |at: usize, token: &str| -> Result<f32> {
        // `_` is a padding's word, not a gap's: a gap has two values and both of them are distances.
        if token == super::box_spacing::UNSTATED {
            return Err(Error::new(
                at,
                "a gap is a distance between rows and between columns, so both of its values are \
                 written — `_` is a box's word: write `p=(8pt, _, _, 36pt)` where four sides belong",
            ));
        }
        length::layout(token, "a gap").map_err(|error| Error::new(at, error.message().to_owned()))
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
