// Responsibility: The size grammar — the three keywords and the five units — parsed once into a
// `Spec` the proc macro renders and `Size` reads.

//! The `w=` / `h=` vocabulary.
//!
//! ```text
//! w="100pt"      w="100pt"     // fixed, in points — `100px` is refused, see below
//! h="50%"                    // of the parent
//! w="80vmin"   h="50vmax"    // of the window's smaller / larger side
//! w="fill"     h="fit"       // `stretch`, `fold`/`fill-min`
//! w="fit(min)"                // the minimum intrinsic: the longest unbreakable stretch
//! w="fit(max)"                // the maximum intrinsic: the whole content, unwrapped
//! w="fill(2)"                // twice the weight: the share belongs to the size
//! w="min(100%, 600pt)"         // that size, never wider than 600 px
//! w="max(200pt, 30%)"          // that size, never narrower than 200 px
//! w="clamp(240pt, fill, 480pt)"  // a share, with a floor and a ceiling
//! ```
//!
//! Three keywords and five units, and every unit stores a **ratio**, not a percentage: `50%` is
//! `0.5`, because the layout pass multiplies and does not divide. The division happens here, once.
//!
//! A size is **laid out**, so its length is a layout length and a bare number is points. `px` is
//! refused here rather than converted: a device unit would make a box's size a function of the
//! display, and a layout is authored once per viewport. The refusal names the fix, and the unit itself
//! is `riode_grammar::length`'s — one door for every length in the DSL.
//!
//! A malformed value is a sentence, not a zero: a size that silently becomes `0` collapses a box, and
//! that reads as a layout bug rather than as a typo.

use super::error::{Error, Result};
use super::length::{self, MeasureError};
use super::text;
use super::Finite;

/// A parsed size declaration.
///
/// Not `Copy`: a bounded size owns the size it bounds, so `min(100%, 600)` is one value rather than
/// a pointer to one — the parse is a tree of at most two nodes and cloning it costs nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Spec {
    /// A fixed length in points.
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
    /// The content's *preferred* size: what it takes at the space it is offered.
    Fit,
    /// The content's **minimum** size — for a run of text, the longest stretch it cannot break.
    ///
    /// The same measurement the shrink floor uses ([`crate::track`]'s `fit` is the preferred one), so
    /// `w="fit(min)"` is "as narrow as this can get without breaking a word", and it is the one
    /// reading that makes a column of labels stop at its longest label.
    FitMin,
    /// The content's **maximum** size — for a run of text, the whole run on one line.
    ///
    /// `w="fit(max)"` is "as wide as this would be if nothing wrapped it", which is what a
    /// `nowrap` box measures but without giving up wrapping for the box's own content.
    FitMax,
    /// Nobody stated a size — the box takes its content's, and a container may stretch it.
    ///
    /// The word an arm writes to give a size *back* (`if compact { w="auto" }`), which is why it is
    /// in the grammar rather than only in the default: `fit` says the same "as big as my content" but
    /// as a decision the box makes, so a stretched container leaves it alone.
    Auto,
    /// As large as the parent allows, sharing it by `weight`.
    ///
    /// The weight lives here rather than in a `grow=` beside the size: one fact, stated once, in
    /// the attribute the reader is already looking at. `fill` is `fill(1)`.
    Fill {
        /// The allocation weight, at least 1.
        weight: u16,
    },
    /// As large as the parent allows, but never smaller than the content.
    Fold,
    /// `min(<size>, <bound>)` — the size, never above `bound` px.
    ///
    /// The bound is a **length in px and nothing else**: `50%` and `fill` have no value until an
    /// allocation exists, and a ceiling that moves with the axis is `clamp(floor, fill, ceiling)`'s
    /// job. One bound, stated second, read once.
    Min { size: Box<Spec>, bound: f32 },
    /// `max(<size>, <bound>)` — the size, never below `bound` px.
    Max { size: Box<Spec>, bound: f32 },
    /// `clamp(<floor>, <size>, <ceiling>)` — a size with both bounds, which is what a weighted size
    /// needs and what `min`/`max` cannot say: `clamp(240, fill, 480)` is a share that never goes
    /// under 240 nor over 480.
    ///
    /// The two bounds are **lengths in points and nothing else**, for the reason [`Spec::Min`]
    /// gives: a bound has to be a number before an allocation exists. Both are stated, because a
    /// size with one bound is `min`/`max` and saying it three ways would be three spellings of one
    /// box.
    Clamp {
        floor: f32,
        size: Box<Spec>,
        ceiling: f32,
    },
}

/// Every keyword a size states, in the order a reader should learn them.
///
/// The closed half of the vocabulary: a size is one of these, a number with a unit suffix, or a
/// `min`/`max` of two of those, or a `clamp` of three. `fill(<weight>)`, `min(…)`, `max(…)` and
/// `clamp(…)` are the four forms that carry arguments, so they are named in prose rather than listed
/// as words.
pub const KEYWORDS: &[&str] = &["auto", "fill", "fit", "fit(min)", "fit(max)", "fold"];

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
            "expected a size: `auto`, `fill`, `fill(<weight>)`, `fit`, `fit(min)`, `fit(max)`, \
             `fold`, a pixel value, a percentage, or `vw`/`vh`/`vmin`/`vmax`",
        ));
    }
    // The keywords are the whole value, so no unit arithmetic applies. `normalize` folds `fill_min`,
    // `fill-min` and `FILLMIN` into one word, which is the kit's rule for every keyword table.
    match text::normalize(raw).as_str() {
        // `stretch` is CSS's name for the same thing, and `fill-min` for `fold`.
        "fill" | "stretch" => return Ok(Spec::Fill { weight: 1 }),
        "fit" => return Ok(Spec::Fit),
        // `fit(last)` is not a word: the baseline vocabulary has a `last`, a measurement has two ends
        // and they are named after what they are — the smallest and the largest.
        "fit(min)" => return Ok(Spec::FitMin),
        "fit(max)" => return Ok(Spec::FitMax),
        "auto" | "unset" => return Ok(Spec::Auto),
        // `normalize` reads `_` as `-` but does not delete it, so both spellings are named.
        "fold" | "fill-min" | "fillmin" => return Ok(Spec::Fold),
        _ => {}
    }
    // `fill(2)` — the weighted spelling. Read after the bare keyword so `fill` stays one word, and
    // before the units so a `fill` argument that happens to end in `px` is not read as a length.
    for name in ["fill", "stretch"] {
        if let Some(argument) = text::call(raw, name) {
            return text::weight(argument, 0)
                .map(|weight| Spec::Fill { weight })
                .map_err(|error| at(error, raw));
        }
    }
    // A bounded size: `min(<size>, <bound>)` and `max(<size>, <bound>)`. Read here rather than with
    // the keywords because the first argument is itself any size, and before the units because a
    // bound's own text must never be read as a suffix of the whole value.
    for name in ["min", "max"] {
        if let Some(argument) = text::call(raw, name) {
            return bounded_size(argument, name == "min", raw);
        }
    }
    // Both bounds at once: `clamp(<floor>, <size>, <ceiling>)`. Read here for the same reason as
    // `min`/`max` — its middle argument is any size — and named after the CSS function it is.
    if let Some(argument) = text::call(raw, "clamp") {
        return clamped_size(argument, raw);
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
    // A stated point — and `px` is refused with its reason, which is the one place a grammar says no
    // to a unit the rest of the DSL takes. A written number states its unit like every other written
    // length: `w="240pt"` is refused, `w="240pt"` and the unquoted `w=240` are the same size.
    match length::laid_out(raw) {
        Ok(points) => Ok(Spec::Fixed(points)),
        // The two refusals no grammar may word differently, passed through as the length module says
        // them: a device unit on something arranged, and a number that states no unit at all.
        Err(error @ (MeasureError::DeviceUnitOnLayout | MeasureError::NoUnit)) => {
            Err(length::refusal(error, raw, "a size"))
        }
        Err(_) => Err(Error::new(
            0,
            format!(
                "`{raw}` is not a size: write `auto`, `fill` (`stretch`), `fit`, `fit(min)`, \
                 `fit(max)`, `fold` (`fill-min`), `fill(<weight>)`, a length in `pt`, a percentage, \
                 or `vw`/`vh`/`vmin`/`vmax`"
            ),
        )),
    }
}

/// One bounded size: two operands, one of which is the pixel bound.
///
/// `min()` and `max()` are **symmetric** — `min(100%, 600)` and `min(600, 100%)` are one box — so the
/// order the author wrote is not a rule to memorise. Whichever operand is a plain pixel length is the
/// bound, and the other is the size; when both are pixels the two assignments agree, because the
/// answer is the same clamp either way.
///
/// The bound must be a pixel length: `%`, `fill` and `fit` have no value to compare against before an
/// allocation exists, and a *weighted* size that is bounded is `clamp(floor, fill, ceiling)`. Refusing
/// that is what keeps a bound from becoming a second, moving notion of the same thing.
fn bounded_size(argument: &str, ceiling: bool, raw: &str) -> Result<Spec> {
    let parts = text::list(argument);
    if parts.len() != 2 || parts.iter().any(|part| part.is_empty()) {
        return Err(Error::new(
            0,
            format!(
                "`{raw}`: a bounded size takes two arguments — a size and a pixel bound, as in \
                 `min(100%, 600)`"
            ),
        ));
    }
    let mut size: Option<Spec> = None;
    let mut bound: Option<f32> = None;
    for part in &parts {
        match (px_length(part), bound.is_some()) {
            (Some(px), false) => bound = Some(px),
            _ => size = Some(parse(part)?),
        }
    }
    let (Some(size), Some(bound)) = (size, bound) else {
        return Err(Error::new(
            0,
            format!(
                "`{raw}`: one of the two arguments of a bounded size has to be a pixel length — `%` \
                 and `fill` have no value until the space is allocated, so a weighted size that is \
                 bounded is `clamp(floor, fill, ceiling)`"
            ),
        ));
    };
    Ok(match ceiling {
        true => Spec::Min {
            size: Box::new(size),
            bound,
        },
        false => Spec::Max {
            size: Box::new(size),
            bound,
        },
    })
}

/// `clamp(<floor>, <size>, <ceiling>)`: a size with both bounds, in that order.
///
/// The order is the argument order of CSS's `clamp` and of `Sizing::clamp`, and unlike `min`/`max` it
/// is not symmetric: the middle is the size and the two ends are bounds. A `fill` in either end is
/// refused with the same sentence a `min` gives — a bound that moves with the allocation is not a
/// bound — and `px` is refused because a layout size may not follow the display.
fn clamped_size(argument: &str, raw: &str) -> Result<Spec> {
    let parts = text::list(argument);
    if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
        return Err(Error::new(
            0,
            format!(
                "`{raw}`: `clamp` takes three arguments — a floor, a size and a ceiling, as in \
                 `clamp(240, fill, 480)`"
            ),
        ));
    }
    let (Some(floor), Some(ceiling)) = (px_length(parts[0]), px_length(parts[2])) else {
        return Err(Error::new(
            0,
            format!(
                "`{raw}`: the floor and the ceiling of `clamp` have to be lengths in points — `%`, \
                 `fill` and `fit` have no value until the space is allocated, so \
                 `clamp(240, fill, 480)` is the whole of what this word can say"
            ),
        ));
    };
    if floor > ceiling {
        return Err(Error::new(
            0,
            format!(
                "`{raw}`: the floor of `clamp` is above its ceiling ({floor} > {ceiling}), so no \
                 box can satisfy it"
            ),
        ));
    }
    Ok(Spec::Clamp {
        floor,
        size: Box::new(parse(parts[1])?),
        ceiling,
    })
}

/// A plain length, which is the only thing a bound may be: a number in points, never negative.
///
/// A bound is part of a size, so it reads the size door: `min(100%, 600)` is the short form and
/// `600pt` the stated one, and `600px` is refused rather than silently becoming a bound that moves
/// with the display.
fn px_length(part: &str) -> Option<f32> {
    match length::laid_out(part.trim()) {
        Ok(points) if points >= 0.0 => Some(points),
        _ => None,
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
