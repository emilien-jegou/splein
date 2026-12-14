// Responsibility: The box-spacing grammar — one to four lengths for `p`/`m` and their axes — parsed
// once for the attribute path and for `Padding::from`/`Margin::from`.

//! CSS's four-sided shorthand, unchanged: `"12"` sets every side, `"10 20"` is vertical then
//! horizontal, `"10 20 30"` is top, horizontal, bottom, and `"10 20 30 40"` runs clockwise from the
//! top.
//!
//! `_` is one side the author did not write — `"8pt _ _ 36pt"` states the top and the left and leaves
//! the other two to whatever else declares them. It is the same word placement reads in `at=(0, _)`,
//! and it is why a side is an `Option` here: a zero is a value, and so is a side nobody wrote.
//!
//! A padding and a margin are *laid out*, so each token is a length: `12pt` is a distance and
//! `10%` is a share, `12px` is refused for the reason [`length::layout`] states, and so is a number
//! that states no unit. A share is resolved once, against the containing block's inline size — see
//! [`Side::resolve`], which is the whole of the rule.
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

/// The one token that means "this side was not written": the same word placement reads in `at=(0, _)`.
pub const UNSTATED: &str = "_";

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

/// One side's value: a distance in the layout's space, or a share of the containing block.
///
/// Two variants rather than one number, because a percentage is not a length that happened to escape
/// resolution — it is a *different kind of answer*, and the only place it becomes a number is
/// [`Self::resolve`], where the box that contains it is known.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Side {
    /// A laid-out distance, in logical points.
    Points(f32),
    /// A device distance, in surface pixels: `2px` is `2 / scale` points.
    Pixels(f32),
    /// A fraction of the containing block's inline size: `10%` is `0.1`.
    Percent(f32),
}

impl Side {
    /// The side in points, against the inline size it is a share of.
    ///
    /// A share of an *indefinite* size is zero, not a guess: a percentage never contributes to
    /// determining the size it is measured against, which is the same rule CSS states for a
    /// percentage against an auto-sized containing block. `against` is therefore `None` only where
    /// the caller genuinely has no containing block to name.
    pub fn resolve(self, against: Option<f32>, scale: f32) -> f32 {
        match self {
            Self::Points(points) => points,
            Self::Pixels(pixels) => pixels / if scale.is_finite() && scale > 0.0 { scale } else { 1.0 },
            // An indefinite size is `None` *or* an infinite one: an axis nothing bounded has no
            // width to take a share of, so the share is zero rather than a product with infinity.
            Self::Percent(ratio) => match against {
                Some(size) if size.is_finite() => ratio * size.max(0.0),
                _ => 0.0,
            },
        }
    }
}

/// A parsed box spacing, in CSS order.
///
/// Each side is `None` when the form wrote `_` for it — *unstated*, which is not zero: it is the
/// permission another declaration has to fill it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// Top inset.
    pub top: Option<Side>,
    /// Right inset.
    pub right: Option<Side>,
    /// Bottom inset.
    pub bottom: Option<Side>,
    /// Left inset.
    pub left: Option<Side>,
    /// Which form was written.
    pub arity: Arity,
}

impl Spec {
    /// The four sides, top first, as written.
    pub fn sides(self) -> [Option<Side>; 4] {
        [self.top, self.right, self.bottom, self.left]
    }
}

/// Parses one box-spacing declaration.
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    if tokens.is_empty() {
        return Err(Error::new(
            0,
            "a box spacing needs one to four lengths, e.g. `10pt` or `10pt 20pt`",
        ));
    }
    if tokens.len() > 4 {
        return Err(Error::new(
            tokens[4].0,
            "a box spacing takes at most four values — top, right, bottom, left",
        ));
    }
    let mut values: [Option<Side>; 4] = [None; 4];
    for (at, (offset, token)) in tokens.iter().enumerate() {
        // `_` is *unstated*, which the type carries so the lowering can leave the side alone. In the
        // one-value form there is no side to leave: `_` there would state nothing at all.
        if *token == UNSTATED {
            if tokens.len() == 1 {
                return Err(Error::new(
                    *offset,
                    "a box spacing of one value states every side, so `_` has nothing to skip — \
                     write `_` in a form of two to four values",
                ));
            }
            continue;
        }
        values[at] = Some(
            length::share(token, "a padding")
                .map_err(|error| Error::new(*offset, error.message().to_owned()))?,
        );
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
