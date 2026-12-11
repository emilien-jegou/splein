// Responsibility: The grid-columns grammar — `cols=`'s count and CSS's repeat forms — parsed once
// into a `Spec` the proc macro renders and `GridCols` reads.

//! The `cols=` vocabulary: a fixed count, or CSS's `repeat()` over a minimum cell width.
//!
//! ```text
//! cols="3"
//! cols="repeat(auto-fit, 180)"
//! cols="repeat(auto-fill, 120)"
//! ```
//!
//! `auto-fit` lets the last band stretch its cells to fill the row; `auto-fill` keeps each cell at
//! the minimum and leaves the row's leftover space alone. Both recompute every layout pass, which is
//! why the minimum is a length and not a computed count.
//!
//! Two refusals are this stage's, not CSS's: a count of zero (which resolves to no columns, and no
//! layout), and a non-finite minimum (which a fit cannot divide by). Both used to be silent in one
//! of the two implementations — the attribute refused `0` and the run-time reader accepted it — which
//! is the divergence this module exists to end.
//!
//! Named tracks and spans are out of scope: `cols` is a count, not a template.

use super::error::{Error, Result};
use super::text;
use super::Finite;

/// A parsed `cols=` declaration.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Spec {
    /// Exactly `n` columns.
    Count(u32),
    /// As many columns of at least `min` px as fit; cells stretch into the leftover.
    Fit {
        /// The per-cell minimum, in logical px.
        min: f32,
    },
    /// As many columns of at least `min` px as fit; cells keep `min`.
    Fill {
        /// The per-cell minimum, in logical px.
        min: f32,
    },
}

/// Parses a `cols=` value.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(0, "expected a column count, or `repeat(auto-fit, <min>)`"));
    }
    if let Some(rest) = raw
        .strip_prefix("repeat(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let (mode, min) = rest.split_once(',').ok_or_else(|| {
            Error::new(
                raw.find('(').map_or(0, |at| at + "repeat(".len()),
                "`repeat` takes a mode and a minimum: `repeat(auto-fit, <min>)`",
            )
        })?;
        let min_at = raw.find(min.trim()).unwrap_or(0);
        let min = text::number(min.trim()).map(Finite::get).ok_or_else(|| {
            Error::new(min_at, format!("`{}` is not a width in px", min.trim()))
        })?;
        let mode_at = raw.find('(').map_or(0, |at| at + 1);
        return match text::normalize(mode).as_str() {
            "auto-fit" => Ok(Spec::Fit { min }),
            "auto-fill" => Ok(Spec::Fill { min }),
            other => Err(Error::new(
                mode_at,
                format!("`{other}` is not a repeat mode: write `auto-fit` or `auto-fill`"),
            )),
        };
    }
    let count: u32 = raw
        .parse()
        .map_err(|_| Error::new(0, format!("`{raw}` is not a column count")))?;
    if count == 0 {
        return Err(Error::new(0, "a column count starts at 1"));
    }
    Ok(Spec::Count(count))
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
