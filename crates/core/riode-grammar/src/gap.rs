// Responsibility: The gap grammar — one value for both axes, or a main/cross pair — parsed once
// for the `gap=` attribute and for `Gap::from`.

//! `gap="8"` sets both axes; `gap="8 16"` is the positional pair, main first.
//!
//! One implementation because the two consumers used to disagree: the compiler
//! path stripped a `px` suffix off both tokens and refused a third, while
//! `Gap::from` split on exactly one space, accepted `px` only on the
//! single-value form, and *panicked* on anything else — so `gap="8px 16px"`
//! compiled and took the app down at startup.

use super::error::{Error, Result};
use super::text;

/// A parsed gap: one value for both axes, or a pair, main first.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The main-axis gap, in logical px.
    pub main: f32,
    /// The cross-axis gap; `None` means "the same as main", the one-value form.
    pub cross: Option<f32>,
}

/// Parses one gap value.
///
/// A `px` suffix is accepted on *each* token, which is the shape the px grammar
/// allowed before `gap` had a vocabulary of its own.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    let number = |at: usize, token: &str| -> Result<f32> {
        let bare = token.strip_suffix("px").unwrap_or(token);
        let value = text::number(bare).ok_or_else(|| {
            Error::new(at, format!("`{token}` is not a number of pixels"))
        })?;
        text::finite(value, at, "a number of pixels")
    };
    let Some((first_at, first)) = tokens.first().copied() else {
        return Err(Error::new(
            0,
            "a gap needs a value: a number, or a pair `\"8 16\"` (main first)",
        ));
    };
    let main = number(first_at, first)?;
    let cross = match tokens.get(1).copied() {
        None => None,
        Some((at, token)) => {
            if tokens.len() > 2 {
                return Err(Error::new(
                    at,
                    "a gap is one value or two — main first, then cross",
                ));
            }
            Some(number(at, token)?)
        }
    };
    Ok(Spec { main, cross })
}

#[cfg(test)]
#[path = "gap_tests.rs"]
mod tests;
