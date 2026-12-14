// Responsibility: The track grammar — `cols=`/`rows=`'s track list — parsed once into `Track`s the
// proc macro renders and the layout pass reads.

//! The `cols=` / `rows=` vocabulary: a list of tracks, each stating how it allocates space.
//!
//! ```text
//! cols=3                                     // a count: three equally weighted tracks
//! cols="200pt | fill | 120pt"                   // fixed, weighted, fixed
//! cols="fit | fill(2) | clamp(120pt, fill, 300pt)" // content, twice the weight, bounded
//! cols="clamp(180pt, fill, 320pt) | 80pt"   // bounded allocation
//! cols="fit | repeat(2, fill(2) fill) | fit" // a repeated sequence
//! cols="repeat(auto, clamp(180pt, fill, 320pt))" // count derived from the content box
//! cols="fit(min) | fill | fit(max)"          // the two ends of one measurement
//! ```
//!
//! **`fit` has three readings.** Content does not have one natural width: it has the narrowest it
//! can be without breaking (`fit(min)` — for text, its longest unbreakable stretch), the size it
//! settles at in the space it is offered (`fit`), and everything it would take with nothing wrapping
//! it (`fit(max)`). A track names the one it wants, and `fit` alone is the middle.
//!
//! Two separators, and they never mix: tracks at the top level are separated by `|`, and a
//! `repeat`'s sequence is separated by whitespace. One separator per position is what keeps the
//! grammar unambiguous — the same rule `roadmap/dsl.md` states as "one keyword per kind".
//!
//! **`fill` carries no content floor.** A track of weight 1 does not grow to fit its widest item:
//! CSS's automatic minimum sizing is the behaviour this vocabulary deliberately does not reproduce,
//! and an author who wants a floor writes `clamp(fit, fill, <max>)` or `clamp(<pt>, fill, <max>)`.
//! `fit` is exactly the content size.
//!
//! **`fold` is not a track.** It stays the item-side ceiling (`w="fold"`); a track that wants one
//! writes `clamp(<floor>, fill, <ceiling>)`, because a track's "natural size" is a property of its
//! items rather than of the track, and admitting both spellings would give one fact two names.
//!
//! **The literal is a count; a string is an expression.** `cols=3` is three `fill` tracks of weight 1,
//! because an unquoted number is the one thing no track expression can mean: a bare number inside an
//! expression is a length in points, so `cols="200pt | fill"` is a 200pt track beside a weighted one,
//! and `cols="200pt"` is **one** 200pt track. `cols="3pt"` is a 3pt track, which is a silly layout but a
//! consistent one — and consistency is the point: the meaning of a number does not change with the
//! shape of the value it sits in.
//!
//! The count lives on `TrackList`'s `From<u32>` (which is what the attribute's integer literal
//! reaches) and this parser never sees a count at all. Reading this file is how a string is read;
//! writing `cols=3` is a call to the other door.
//!
//! Out of scope on purpose, each refused with a message rather than parsed loosely: a cross-axis
//! mode (`independent`, the masonry lane word) is not a track and belongs to the axis, not to this
//! list; a `repeat` may not contain another `repeat`; `repeat(auto, …)` repeats exactly one track,
//! because a count derived from available space has one width to divide.

use super::error::{Error, Result};
use super::length::{self, MeasureError};
use super::text;

/// One track: how it allocates the space it is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    /// Exactly this many logical points.
    Fixed(f32),
    /// A ratio of the container's extent on this axis, stored as a ratio (`50%` is `0.5`).
    Percent(f32),
    /// A ratio of the window's width.
    Vw(f32),
    /// A ratio of the window's height.
    Vh(f32),
    /// A ratio of the window's smaller side.
    Vmin(f32),
    /// A ratio of the window's larger side.
    Vmax(f32),
    /// Exactly the content's size.
    Fit,
    /// Exactly the content's **minimum** size: the narrowest it can be without breaking. For a run
    /// of text that is its longest unbreakable stretch — the same number the shrink floor reads.
    FitMin,
    /// Exactly the content's **maximum** size: all of it, with nothing wrapped.
    FitMax,
    /// Weighted available space. No content floor: see the module note.
    Fill {
        /// The allocation weight, at least 1.
        weight: u16,
    },
    /// Weighted available space between an explicit minimum and maximum.
    Clamp {
        /// The floor: a length, or the content's size.
        min: Floor,
        /// The allocation weight inside the bounds.
        weight: u16,
        /// The ceiling in logical points.
        max: f32,
    },
    /// The smaller of two lengths: `min(25%, 280)` — a sidebar that is a quarter of the space or
    /// 280 pt, whichever is less.
    ///
    /// Both operands are **lengths** (points, a percentage, a viewport unit, or another `min`/`max` of
    /// those), never `fill`/`fit`/`clamp`: a bound that read the content would make the track's size
    /// depend on the very thing it bounds, which is what `clamp` separates into a floor and a ceiling
    /// and what `fit` already states on its own.
    Min(Box<Track>, Box<Track>),
    /// The larger of two lengths: `max(200, 30%)`, on [`Min`](Track::Min)'s rule.
    Max(Box<Track>, Box<Track>),
    /// A track sequence, written once and placed `count` times.
    Repeat {
        /// How many times the sequence repeats.
        count: Repeat,
        /// The sequence. Exactly one track when `count` is [`Repeat::Auto`].
        tracks: Vec<Track>,
    },
}

/// A track's lower bound: a length, or the content's own size.
///
/// `Floor` and not `Bound`: core already states a `Bound` for a constraint's ceiling
/// (`foundation::units::Bound`, `At` or `Unbounded`), and two meanings under one word is the
/// collision a shared vocabulary exists to avoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Floor {
    /// A number of logical points.
    Px(f32),
    /// The content's size.
    Fit,
}

/// How many times a `repeat` repeats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    /// Written as a count.
    Exactly(u32),
    /// Derived from the available space each layout pass.
    Auto,
}

/// Every keyword one track states, in the order a reader should learn them.
///
/// `fold` is deliberately absent: it is an item size, and a *track* states its bounds as a
/// `clamp(<floor>, fill, <ceiling>)`, which this table names in prose because it carries arguments.
pub const KEYWORDS: &[&str] = &["fill", "fit", "fit(min)", "fit(max)"];

/// A viewport unit: its suffix and the track it builds.
type Unit = (&'static str, fn(f32) -> Track);

/// The four viewport units, longest suffix first, because `vmin` ends in `min` and `vw` in `w`.
const UNITS: [Unit; 4] = [
    ("vmin", Track::Vmin),
    ("vmax", Track::Vmax),
    ("vw", Track::Vw),
    ("vh", Track::Vh),
];

/// Parses a `cols=`/`rows=` **expression** into its tracks.
///
/// A quoted value is a list of tracks, and every bare number in it is a length in points. There is
/// count form here: a count is what the unquoted literal means (`cols=3`, `From<u32>`), so
/// no `px`: `cols="3pt"` is one 3pt track rather than three columns. One number, one meaning, by
/// whether it was quoted.
pub fn parse(input: &str) -> Result<Vec<Track>> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(
            0,
            "expected a track list: `200 | fill`, `clamp(180, fill, 320)`, `repeat(auto, <track>)` — \
             a bare count is written without quotes, as `cols=3`",
        ));
    }
    let parts = split_top_level(raw, '|');
    let mut tracks = Vec::with_capacity(parts.len());
    for (at, part) in parts {
        let token = part.trim();
        if token.is_empty() {
            return Err(Error::new(at, "a track list has an empty track"));
        }
        tracks.push(one(token, at)?);
    }
    Ok(tracks)
}

/// Parses the *implicit* track — `auto-rows=` / `auto-cols=` — which is one track, not a list.
///
/// The difference is not a second vocabulary: it is the same `one` token, read once. A list is
/// refused because a list states a structure, and the structure it would be stating is the one
/// `rows=`/`cols=` already states — the whole point of an implicit track is the tracks the author did
/// *not* list, which are however many the children make. `repeat` goes with it for the same reason:
/// it states a count where the count is not the author's to state.
pub fn parse_one(input: &str) -> Result<Track> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(
            0,
            "expected one track: `160`, `50%`, `fit`, or `clamp(100, fill, 240)`",
        ));
    }
    // A bare number is a length here, exactly as it is in the list grammar: this value is one track
    // by definition, so the reading an author gets is the one `w="120pt"` gives.
    let parts = split_top_level(raw, '|');
    if parts.len() > 1 {
        return Err(Error::new(
            0,
            "an implicit track is one track: it sizes every track past the stated list, so a list belongs in `rows=`/`cols=`",
        ));
    }
    let (at, token) = parts[0];
    let token = token.trim();
    if token.is_empty() {
        return Err(Error::new(at, "expected one track"));
    }
    if text::call(token, "repeat").is_some() {
        return Err(Error::new(
            at,
            "an implicit track is one track: `repeat` states a count, and here the count is how many tracks the children make",
        ));
    }
    one(token, at)
}

/// One track token.
fn one(token: &str, at: usize) -> Result<Track> {
    match text::normalize(token).as_str() {
        "fit" => return Ok(Track::Fit),
        "fill" => return Ok(Track::Fill { weight: 1 }),
        _ => {}
    }
    if let Some(argument) = text::call(token, "fit") {
        return fitted(argument, at);
    }
    if let Some(argument) = text::call(token, "fill") {
        return Ok(Track::Fill {
            weight: text::weight(argument, at)?,
        });
    }
    if text::normalize(token) == "fold" {
        return Err(Error::new(
            at,
            "`fold` is an item size, not a track: a track states its bounds as `clamp(<floor>, fill, <ceiling>)`",
        ));
    }
    if let Some(argument) = text::call(token, "clamp") {
        return clamped(argument, at);
    }
    if let Some(argument) = text::call(token, "min") {
        return lesser(argument, at, Smaller::Min);
    }
    if let Some(argument) = text::call(token, "max") {
        return lesser(argument, at, Smaller::Max);
    }
    if let Some(argument) = text::call(token, "repeat") {
        return repeated(argument, at);
    }
    length(token, at)
}

/// `fit(<min|max>)` — which end of the content's measurement the track reads.
///
/// The two arguments are the only ones, and the refusal names them: content has one minimum and one
/// maximum, and a word in between (`fit(middle)`, `fit(average)`) would be a size nobody could
/// point at in the content itself.
fn fitted(argument: &str, at: usize) -> Result<Track> {
    match text::normalize(argument).as_str() {
        "min" => Ok(Track::FitMin),
        "max" => Ok(Track::FitMax),
        other => Err(Error::new(
            at,
            format!(
                "`fit({other})` is not a measurement: write `fit` for the content's own size, `fit(min)` for the narrowest it can be without breaking, or `fit(max)` for all of it unwrapped"
            ),
        )),
    }
}

/// `clamp(<min>, <fill|fill(n)>, <max>)`.
fn clamped(argument: &str, at: usize) -> Result<Track> {
    let parts = split_top_level(argument, ',');
    if parts.len() != 3 {
        return Err(Error::new(
            at,
            "`clamp` takes a minimum, an allocation, and a maximum: `clamp(180pt, fill, 320pt)`",
        ));
    }
    let (min_at, min) = parts[0];
    let (middle_at, middle) = parts[1];
    let (max_at, max) = parts[2];
    let min = match text::normalize(min).as_str() {
        "fit" => Floor::Fit,
        _ => Floor::Px(points(min, at + min_at)?),
    };
    let weight = match text::normalize(middle).as_str() {
        "fill" => 1,
        other => match text::call(other, "fill") {
            Some(argument) => text::weight(argument, at + middle_at)?,
            None => {
                return Err(Error::new(
                    at + middle_at,
                    format!("`{other}` is not an allocation: write `fill` or `fill(<weight>)`"),
                ))
            }
        },
    };
    let max = points(max, at + max_at)?;
    if matches!(min, Floor::Px(floor) if floor > max) {
        return Err(Error::new(
            at + min_at,
            format!("a clamp's minimum is above its maximum ({max})"),
        ));
    }
    Ok(Track::Clamp { min, weight, max })
}

/// Which of the two bounds a `min`/`max` call states.
#[derive(Clone, Copy, PartialEq)]
enum Smaller {
    Min,
    Max,
}

/// `min(<length>, <length>)` / `max(<length>, <length>)`.
///
/// Both sides go through [`one`], so a viewport unit or a percentage reads here exactly as it does
/// anywhere else in the list; only the *shape* is restricted, and a `fill`, `fit`, `clamp` or
/// `repeat` on either side is refused with the rule rather than resolved to something surprising.
fn lesser(argument: &str, at: usize, which: Smaller) -> Result<Track> {
    let parts = split_top_level(argument, ',');
    if parts.len() != 2 {
        return Err(Error::new(
            at,
            match which {
                Smaller::Min => "`min` takes two lengths: `min(25%, 280)`",
                Smaller::Max => "`max` takes two lengths: `max(200, 30%)`",
            },
        ));
    }
    let (first_at, first) = parts[0];
    let (second_at, second) = parts[1];
    let first = one(first.trim(), at + first_at)?;
    let second = one(second.trim(), at + second_at)?;
    for (side, span) in [(&first, first_at), (&second, second_at)] {
        if !is_length(side) {
            return Err(Error::new(
                at + span,
                "`min`/`max` bound one length by another: both sides are pt, percentages or viewport \
                 units — `fill` and `fit` already state a size, and `clamp` states a floor and a \
                 ceiling",
            ));
        }
    }
    Ok(if which == Smaller::Min {
        Track::Min(Box::new(first), Box::new(second))
    } else {
        Track::Max(Box::new(first), Box::new(second))
    })
}

/// Whether a track is a length: the one shape `min`/`max` and a `repeat(auto, …)` floor accept.
fn is_length(track: &Track) -> bool {
    match track {
        Track::Fixed(_)
        | Track::Percent(_)
        | Track::Vw(_)
        | Track::Vh(_)
        | Track::Vmin(_)
        | Track::Vmax(_) => true,
        Track::Min(a, b) | Track::Max(a, b) => is_length(a) && is_length(b),
        _ => false,
    }
}

/// `repeat(<count|auto>, <sequence>)`.
fn repeated(argument: &str, at: usize) -> Result<Track> {
    let (head, sequence) = argument.split_once(',').ok_or_else(|| {
        Error::new(
            at,
            "`repeat` takes a count and a track sequence: `repeat(3, fill)`",
        )
    })?;
    let count = match text::normalize(head).as_str() {
        "auto" => Repeat::Auto,
        // The retired CSS-shaped modes. Their `-fit`/`-fill` split said *whether the last band
        // stretches*, which the repeated track now says itself as its bounds, so the migration is
        // stated rather than silently reinterpreted — a gallery written the old way would otherwise
        // keep its columns and lose its stretch.
        "auto-fit" | "auto-fill" => {
            return Err(Error::new(
                at,
                format!(
                    "`{}` is no longer a repeat mode: write `repeat(auto, <min>)` to keep the minimum, or `repeat(auto, clamp(<min>, fill, <max>))` to let the tracks stretch",
                    head.trim()
                ),
            ))
        }
        _ => match head.trim().parse::<u32>() {
            Ok(0) | Err(_) => {
                return Err(Error::new(
                    at,
                    format!("`{}` is not a repeat count: write a whole number from 1, or `auto`", head.trim()),
                ))
            }
            Ok(count) => Repeat::Exactly(count),
        },
    };
    let sequence = sequence.trim();
    if sequence.is_empty() {
        return Err(Error::new(at, "`repeat` has no track to repeat"));
    }
    // A `repeat`'s own sequence is whitespace-separated; the top level is `|`-separated.
    let items: Vec<(usize, &str)> = if sequence.contains('|') {
        split_top_level(sequence, '|')
    } else {
        split_top_level(sequence, ' ')
            .into_iter()
            .filter(|(_, part)| !part.trim().is_empty())
            .collect()
    };
    let mut tracks = Vec::with_capacity(items.len());
    for (item_at, item) in items {
        let token = item.trim();
        if token.is_empty() {
            return Err(Error::new(at + item_at, "a repeated sequence has an empty track"));
        }
        if text::call(token, "repeat").is_some() {
            return Err(Error::new(
                at + item_at,
                "a `repeat` may not contain another `repeat`: write the count once",
            ));
        }
        tracks.push(one(token, at + item_at)?);
    }
    if count == Repeat::Auto && tracks.len() != 1 {
        return Err(Error::new(
            at,
            "`repeat(auto, …)` repeats one track: a count derived from the available space has one width to divide",
        ));
    }
    if count == Repeat::Auto && !tracks.first().is_some_and(states_a_minimum) {
        return Err(Error::new(
            at,
            "`repeat(auto, …)` needs a track that states a minimum: write `repeat(auto, 180)` or `repeat(auto, clamp(180, fill, 320))`",
        ));
    }
    Ok(Track::Repeat { count, tracks })
}

/// Whether a repeated track states the minimum an automatic count divides the space by.
///
/// The count is `floor((available + gap) / (minimum + gap))`, so a track with no stated floor has
/// no count — `repeat(auto, fill)` asks for as many tracks as fit around a width of nothing. A
/// length, a percentage of the space, or a `clamp` with a length below it answer.
///
/// A viewport unit does not: the count divides the **content box**, and a share of the window is
/// not a length the content box can be divided by without asking the window a question the layout
/// pass deliberately does not ask.
fn states_a_minimum(track: &Track) -> bool {
    match track {
        Track::Fixed(_) | Track::Percent(_) => true,
        Track::Clamp { min, .. } => matches!(min, Floor::Px(_)),
        // A bound of two lengths is a length, and the count divides the content box — so the
        // viewport family stays out for the same reason it does above.
        Track::Min(a, b) | Track::Max(a, b) => states_a_minimum(a) && states_a_minimum(b),
        _ => false,
    }
}

/// A length: points, a percentage of the container, or a viewport unit.
fn length(token: &str, at: usize) -> Result<Track> {
    let lower = token.to_lowercase();
    for (suffix, build) in UNITS {
        if let Some(number) = lower.strip_suffix(suffix) {
            return Ok(build(ratio(number, at)?));
        }
    }
    if let Some(number) = lower.strip_suffix('%') {
        return Ok(Track::Percent(ratio(number, at)?));
    }
    Ok(Track::Fixed(points(token, at)?))
}

/// A ratio from a percentage-shaped number (`50` in `50%`, `20` in `20vw`).
///
/// The number in front of `%` is not a length: the unit *is* the ratio, so this reads the digits and
/// nothing else. It is the one place a bare number belongs in this grammar, and it belongs because
/// `50%` states its unit just as `200pt` does.
fn ratio(number: &str, at: usize) -> Result<f32> {
    let raw = number.trim();
    let value: f32 = raw
        .parse()
        .map_err(|_| Error::new(at, format!("`{raw}` is not a number")))?;
    Ok(value / 100.0)
}

/// A non-negative finite length in points, which must state `pt`.
///
/// A track is a size written in a list, so `200pt` is a track and `200` is refused: the string is the
/// form a reader meets out of context, and the unit there is a fact about the property rather than
/// something the list can imply. `200px` is refused too, rather than converted. The vocabulary
/// sentence is this grammar's own — a track also takes a percentage, a viewport unit, `fit` and
/// `fill` — but the two rules about units are not, because no grammar may word those differently.
fn points(token: &str, at: usize) -> Result<f32> {
    let raw = token.trim();
    let value = match length::laid_out(raw) {
        Ok(value) => value,
        Err(error @ (MeasureError::DeviceUnitOnLayout | MeasureError::NoUnit)) => {
            return Err(length::refusal(error, raw, "a track"))
        }
        Err(_) => {
            return Err(Error::new(
                at,
                format!(
                    "`{raw}` is not a length: write `pt`, a percentage, a viewport unit, `fit`, or \
                     `fill`"
                ),
            ))
        }
    };
    if value < 0.0 {
        return Err(Error::new(at, format!("`{raw}` is negative: a track is a size")));
    }
    Ok(value)
}

/// `input` split on `separator` at parenthesis depth zero, each part with its byte offset.
fn split_top_level(input: &str, separator: char) -> Vec<(usize, &str)> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (at, found) in input.char_indices() {
        match found {
            '(' => depth += 1,
            ')' => depth -= 1,
            found if found == separator && depth == 0 => {
                parts.push((start, &input[start..at]));
                start = at + found.len_utf8();
            }
            _ => {}
        }
    }
    parts.push((start, &input[start..]));
    parts
}

#[cfg(test)]
#[path = "track_tests.rs"]
mod tests;
