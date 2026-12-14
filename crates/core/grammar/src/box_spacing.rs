// Responsibility: The box-spacing grammar — one to four lengths for `p`/`m` and their axes — parsed
// once for the attribute path and for `Padding::from`/`Margin::from`.

//! CSS's four-sided shorthand, unchanged: `"12"` sets every side, `"10 20"` is vertical then
//! horizontal, `"10 20 30"` is top, horizontal, bottom, and `"10 20 30 40"` runs clockwise from the
//! top.
//!
//! A padding and a margin are *laid out*, so each token is a length in points: `12` and `12pt` are
//! the same inset and `12px` is refused, for the reason [`length::layout`] states.
//!
//! Two implementations used to disagree here: the attribute path took one to four values and the
//! Rust path one, so `p="10pt 20pt"` compiled and `Padding::from("10pt 20pt")` answered `ZERO`.
//!
//! The arity is part of the answer, not a detail of the caller. A four-sided value carries a
//! per-side *rank* (CSS's own precedence: `all` < axis < side), and that rank is what lets
//! `p="10pt 20pt"` and `px={4}` disagree in a defined way instead of by write order. So the spec
//! reports which form was written, and both consumers lower it to the constructor that *is* that
//! form.

use super::error::{Error, Result};
use super::length;
use super::text;

/// Which spellings the declaration used — the precedence rank it carries.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Arity {
    /// One value: every side, the weakest rank.
    All,
    /// Two values: a vertical/horizontal pair.
    Axis,
    /// Three or four values: a side named on its own, which outranks the other two forms.
    Sides,
}

/// A parsed box spacing, in CSS order.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// Top inset, in logical points.
    pub top: f32,
    /// Right inset.
    pub right: f32,
    /// Bottom inset.
    pub bottom: f32,
    /// Left inset.
    pub left: f32,
    /// Which form was written.
    pub arity: Arity,
}

/// Parses one box-spacing declaration.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    if tokens.is_empty() {
        return Err(Error::new(
            0,
            "a box spacing needs one to four lengths, e.g. `10` or `10 20`",
        ));
    }
    if tokens.len() > 4 {
        return Err(Error::new(
            tokens[4].0,
            "a box spacing takes at most four values — top, right, bottom, left",
        ));
    }
    let mut values = [0.0f32; 4];
    for (at, (offset, token)) in tokens.iter().enumerate() {
        values[at] = length::layout(token, "a padding")
            .map_err(|error| Error::new(*offset, error.message().to_owned()))?;
    }
    Ok(match tokens.len() {
        1 => Spec {
            top: values[0],
            right: values[0],
            bottom: values[0],
            left: values[0],
            arity: Arity::All,
        },
        2 => Spec {
            top: values[0],
            right: values[1],
            bottom: values[0],
            left: values[1],
            arity: Arity::Axis,
        },
        3 => Spec {
            top: values[0],
            right: values[1],
            bottom: values[2],
            left: values[1],
            arity: Arity::Sides,
        },
        _ => Spec {
            top: values[0],
            right: values[1],
            bottom: values[2],
            left: values[3],
            arity: Arity::Sides,
        },
    })
}

#[cfg(test)]
#[path = "box_spacing_tests.rs"]
mod tests;
