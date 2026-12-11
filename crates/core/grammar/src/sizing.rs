// Responsibility: The size grammar — the three keywords and the five units — parsed once into a
// `Spec` the proc macro renders and `Size` reads.

//! The `w=` / `h=` vocabulary.
//!
//! ```text
//! w="100"      w="100px"     // fixed, logical px
//! h="50%"                    // of the parent
//! w="80vmin"   h="50vmax"    // of the window's smaller / larger side
//! w="fill"     h="fit"       // `stretch`, `fold`/`fill-min`
//! ```
//!
//! Three keywords and five units, and every unit stores a **ratio**, not a percentage: `50%` is
//! `0.5`, because the layout pass multiplies and does not divide. The division happens here, once.
//!
//! This module is the fix for a live divergence rather than a tidy-up: the attribute accepted a `px`
//! suffix (`w="100px"`) because every other length in the DSL does, and `Size::from("100px")` — the
//! run-time twin — parsed the whole token as a number and **panicked**. A theme file and a view could
//! not agree about the most common size in the DSL.
//!
//! A malformed value is a sentence, not a zero: a size that silently becomes `0` collapses a box, and
//! that reads as a layout bug rather than as a typo.

use super::error::{Error, Result};
use super::text;
use super::Finite;

/// A parsed size declaration.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Spec {
    /// A fixed number of logical px.
    Fixed(f32),
    /// A ratio of the parent's extent on this axis.
    Percent(f32),
    /// A ratio of the window's width.
    Vw(f32),
    /// A ratio of the window's height.
    Vh(f32),
    /// A ratio of the window's *smaller* side — the square that fits inside it.
    Vmin(f32),
    /// A ratio of the window's *larger* side.
    Vmax(f32),
    /// As small as the content allows.
    Fit,
    /// As large as the parent allows.
    Fill,
    /// As large as the parent allows, but never smaller than the content.
    Fold,
}

/// A viewport unit's name and the variant it builds.
type Unit = (&'static str, fn(f32) -> Spec);

/// The four viewport units, longest suffix first. Each is a percentage of the window, so all four
/// divide by a hundred the same way.
const UNITS: [Unit; 4] = [
    ("vmin", Spec::Vmin),
    ("vmax", Spec::Vmax),
    ("vw", Spec::Vw),
    ("vh", Spec::Vh),
];

/// Parses a `w=`/`h=` value.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(
            0,
            "expected a size: `fill`, `fit`, `fold`, a pixel value, a percentage, or `vw`/`vh`/`vmin`/`vmax`",
        ));
    }
    // The keywords are the whole value, so no unit arithmetic applies. `normalize` folds `fill_min`,
    // `fill-min` and `FILLMIN` into one word, which is the kit's rule for every keyword table.
    match text::normalize(raw).as_str() {
        // `stretch` is CSS's name for the same thing, and `fill-min` for `fold`.
        "fill" | "stretch" => return Ok(Spec::Fill),
        "fit" => return Ok(Spec::Fit),
        // `normalize` reads `_` as `-` but does not delete it, so both spellings are named.
        "fold" | "fill-min" | "fillmin" => return Ok(Spec::Fold),
        _ => {}
    }
    // The units, longest suffix first: `vmin` and `vmax` also end in `min`/`max`, so a `vw` test
    // cannot reach them, but reading them in one table keeps the five ratio units a single sentence.
    for (suffix, constructor) in UNITS {
        if let Some(number) = raw.strip_suffix(suffix) {
            // Every viewport unit is a percentage of the window, so the ratio is the same division.
            return ratio(number, constructor).map_err(|error| at(error, raw));
        }
    }
    if let Some(number) = raw.strip_suffix('%') {
        return ratio(number, Spec::Percent).map_err(|error| at(error, raw));
    }
    // A bare number, with the `px` suffix every other length in the DSL takes.
    let number = raw.strip_suffix("px").unwrap_or(raw).trim();
    match text::number(number).map(Finite::get) {
        Some(px) => Ok(Spec::Fixed(px)),
        None => Err(Error::new(
            0,
            format!(
                "`{raw}` is not a size: write `fill` (`stretch`), `fit`, `fold` (`fill-min`), \
                 a pixel value, a percentage, or `vw`/`vh`/`vmin`/`vmax`"
            ),
        )),
    }
}

/// A unit's number, as the ratio the variant stores.
fn ratio(number: &str, constructor: fn(f32) -> Spec) -> Result<Spec> {
    match text::number(number.trim()).map(Finite::get) {
        Some(value) => Ok(constructor(value / 100.0)),
        None => Err(Error::new(
            0,
            format!("`{}` is not a number", number.trim()),
        )),
    }
}

/// The error, with the input echoed — a size is one word, so the message can carry it.
fn at(error: Error, raw: &str) -> Error {
    Error::new(error.at(), format!("`{raw}`: {}", error.message()))
}

#[cfg(test)]
#[path = "sizing_tests.rs"]
mod tests;
