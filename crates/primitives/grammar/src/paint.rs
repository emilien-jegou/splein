// Responsibility: The paint grammar — a colour, the two gradient forms, and the top-level material
// list — parsed once into materials the proc macro renders and `Paint` reads.

//! What the right-hand side of `fill=` accepts.
//!
//! ```text
//! fill="red"                                          // a colour, or any spelling of one
//! fill="linear-gradient(90deg, #101014, #1C1C22)"
//! fill="linear-gradient(to right, red, 50% white, blue)"
//! fill="radial-gradient(circle 64pt at 0.5 0.5, #101014, #1C1C22)"
//! fill="#101014, linear-gradient(90deg, …)"            // a material list, in paint order
//! ```
//!
//! Three things this grammar decides so no caller repeats them:
//!
//! - **A bare stop spreads.** `linear-gradient(90deg, red, white, blue)` puts the three stops at
//!   0, 0.5 and 1 — CSS's own answer — and a positioned stop keeps its position. A single stop has
//!   nowhere to spread to and sits at 0.
//! - **An angle is degrees.** `90deg` is written; the four side words (`to top`, `to right`, `to
//!   bottom`, `to left`) are 0, 90, 180 and 270, which is the same table CSS uses.
//! - **A fraction reads two ways.** `0.5` and `50%` are the same stop position, and both must land in
//!   `0..=1` — a stop at `2` is a typo, not a gradient.
//!
//! What it refuses by name: an ellipse, a `farthest-*` sizing, and a stop past the end. Each is a
//! shape the stage does not draw yet, and a parser that accepted it would paint something else.
//!
//! The colours are [`colour`](riode_grammar::colour)'s — one vocabulary for `fill`, `stroke`, `shadow` and a
//! gradient stop — and the materials are this module's, because a list of materials is a paint
//! concept and nothing else in the DSL has one.

use riode_grammar::colour::{self, Spec as Colour};
use riode_grammar::error::{Error, Result};
use riode_grammar::Finite;

/// One stop: where on the axis, and what colour.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Stop {
    /// Position along the axis, `0.0`..`=1.0`.
    pub at: f32,
    /// The colour at that position.
    pub colour: Colour,
}

/// One material of a paint: the smallest thing a `fill=` can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Material {
    /// A flat colour.
    Colour(Colour),
    /// A gradient along an axis.
    Linear {
        /// The axis in degrees.
        angle: f32,
        /// The stops, ascending.
        stops: Vec<Stop>,
    },
    /// A gradient radiating from a point.
    Radial {
        /// The circle's radius in logical px.
        radius: f32,
        /// The centre as box fractions `(x, y)`.
        centre: (f32, f32),
        /// The stops, ascending.
        stops: Vec<Stop>,
    },
}

/// Parses a `fill=` value into its materials, in paint order.
///
/// One material is the usual case and lowers to itself; more than one is a list, and the caller
/// decides whether that is a `Paint::List` or a chain — the grammar does not name either.
pub fn parse(input: &str) -> Result<Vec<Material>> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(0, "expected a paint: a colour or a gradient"));
    }
    let segments = split_top_level_commas(raw);
    // More than one top-level segment is a material list, unless the whole value is one gradient —
    // `linear-gradient(90deg, red, blue)` splits into three segments, which is why the function test
    // comes first.
    if segments.len() > 1 && !is_gradient(raw) {
        let mut materials = Vec::new();
        let mut at = 0;
        for segment in &segments {
            let start = raw[at..].find(segment.as_str()).map_or(at, |found| at + found);
            materials.push(material(segment, start)?);
            at = start + segment.len();
        }
        return Ok(materials);
    }
    Ok(vec![material(raw, 0)?])
}

/// Whether the whole value is one gradient call.
fn is_gradient(raw: &str) -> bool {
    raw.starts_with("linear-gradient(") || raw.starts_with("radial-gradient(")
}

/// One material, at the offset it starts at in the whole value.
fn material(text: &str, at: usize) -> Result<Material> {
    let trimmed = text.trim();
    if let Some(body) = trimmed
        .strip_prefix("linear-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return linear(body, at).map(|(angle, stops)| Material::Linear { angle, stops });
    }
    if let Some(body) = trimmed
        .strip_prefix("radial-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return radial(body, at);
    }
    if trimmed.contains('(') {
        return Err(Error::new(
            at,
            format!(
                "`{trimmed}` is not a paint: write a colour, `linear-gradient(…)`, or \
                 `radial-gradient(…)`"
            ),
        ));
    }
    let colour = colour::parse(trimmed)
        .map_err(|error| Error::new(at, format!("`{trimmed}`: {}", error.message())))?;
    Ok(Material::Colour(colour))
}

/// `linear-gradient(<angle>, <stop>, …)` — the body, without its parentheses.
fn linear(body: &str, at: usize) -> Result<(f32, Vec<Stop>)> {
    let segments = split_top_level_commas(body);
    let Some(header) = segments.first() else {
        return Err(Error::new(at, "`linear-gradient` needs an angle and stops"));
    };
    let angle = angle(header).ok_or_else(|| {
        Error::new(
            at,
            format!(
                "`{header}` is not an angle: write `<n>deg`, or `to top`/`to right`/`to bottom`/\
                 `to left`"
            ),
        )
    })?;
    let stops = stops(&segments[1..], at)?;
    Ok((angle, stops))
}

/// `radial-gradient([circle] <radius> at <x> <y>, <stop>, …)`.
fn radial(body: &str, at: usize) -> Result<Material> {
    let segments = split_top_level_commas(body);
    let Some(header) = segments.first() else {
        return Err(Error::new(at, "`radial-gradient` needs a radius and stops"));
    };
    let (radius, centre) = radial_header(header).ok_or_else(|| {
        Error::new(
            at,
            format!(
                "`{header}` is not a radial header: write `circle <radius> at <x> <y>` — the \
                 `circle` keyword is optional, the radius is a length in `pt` (`32`), the centre is \
                 box fractions (`0.5` or `50%`). Ellipses and `farthest-*` sizings are not drawn yet"
            ),
        )
    })?;
    let stops = stops(&segments[1..], at)?;
    Ok(Material::Radial {
        radius,
        centre,
        stops,
    })
}

/// The radial header's radius and centre.
fn radial_header(header: &str) -> Option<(f32, (f32, f32))> {
    let mut words = header.split_whitespace();
    let mut first = words.next()?;
    // `circle` is the only sizing keyword this stage draws, and it is optional.
    if first == "circle" {
        first = words.next()?;
    }
    let radius = length(first)?;
    if radius <= 0.0 || words.next()? != "at" {
        return None;
    }
    let x = fraction(words.next()?)?;
    let y = fraction(words.next()?)?;
    words.next().is_none().then_some((radius, (x, y)))
}

/// An angle: `<n>deg`, or one of the four side words.
fn angle(token: &str) -> Option<f32> {
    let token = token.trim();
    if let Some(deg) = token.strip_suffix("deg") {
        return riode_grammar::text::number(deg.trim()).map(Finite::get);
    }
    match token {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        _ => None,
    }
}

/// The stop list, with bare stops spread evenly from `0` to `1`.
fn stops(segments: &[String], at: usize) -> Result<Vec<Stop>> {
    let mut parsed: Vec<(Option<f32>, Colour)> = Vec::new();
    for segment in segments {
        if segment.is_empty() {
            return Err(Error::new(at, "an empty gradient stop"));
        }
        let (position, colour_token) = split_stop(segment);
        let colour = colour::parse(colour_token).map_err(|error| {
            Error::new(
                at,
                format!("`{colour_token}` is not a stop colour: {}", error.message()),
            )
        })?;
        parsed.push((position, colour));
    }
    if parsed.is_empty() {
        return Err(Error::new(at, "a gradient needs at least one stop"));
    }
    let last = parsed.len().saturating_sub(1);
    Ok(parsed
        .into_iter()
        .enumerate()
        .map(|(index, (position, colour))| Stop {
            // A bare stop spreads: first at 0, last at 1, the middle ones evenly between. One stop
            // has nowhere to go and sits at 0.
            at: position.unwrap_or(match last {
                0 => 0.0,
                _ => index as f32 / last as f32,
            }),
            colour,
        })
        .collect())
}

/// A stop segment's optional position and its colour.
///
/// **Both orders are accepted**: `0.2 red` is the DSL's (the position reads first, like a CSS stop
/// list written by hand) and `red 20%` is CSS's own. They cannot be confused — a fraction parses as a
/// number and a colour does not — and refusing the CSS order is the kind of asymmetry that makes a
/// stylesheet-trained author's first gradient a compile error.
fn split_stop(segment: &str) -> (Option<f32>, &str) {
    let trimmed = segment.trim();
    let mut words = trimmed.split_whitespace();
    let (Some(first), Some(second)) = (words.next(), words.next()) else {
        // One word is the colour, and nothing positions it.
        return (None, trimmed);
    };
    if let Some(position) = fraction(first) {
        return (Some(position), trimmed[first.len()..].trim());
    }
    // CSS order: the last word is the position, everything before it is the colour.
    if let Some(position) = fraction(second) {
        if words.next().is_none() {
            return (Some(position), trimmed[..trimmed.len() - second.len()].trim());
        }
        // More words than a colour and one position: let the colour parser say what is wrong.
        return (None, trimmed);
    }
    (None, trimmed)
}

/// A fraction: `0.5` or `50%`, inside `0..=1`.
fn fraction(token: &str) -> Option<f32> {
    let token = token.trim();
    if let Some(percent) = token.strip_suffix('%') {
        return riode_grammar::text::number(percent.trim())
            .map(Finite::get)
            .map(|value| value / 100.0)
            .filter(|value| (0.0..=1.0).contains(value));
    }
    riode_grammar::text::number(token)
        .map(Finite::get)
        .filter(|value| (0.0..=1.0).contains(value))
}

/// A radius in logical points — a *laid out* length, so `32` and `32pt` are the same radius and a
/// `px` is not one. `None` lets the caller report the whole header, which is where the vocabulary
/// (`circle <radius> at <x> <y>`) is stated.
fn length(token: &str) -> Option<f32> {
    riode_grammar::length::laid_out(token).ok()
}

/// Splits on commas that sit outside any parenthesis, so `rgba(…, …, …, …)` stays one segment.
fn split_top_level_commas(body: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for character in body.chars() {
        match character {
            '(' => {
                depth += 1;
                current.push(character);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            ',' if depth == 0 => {
                segments.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        segments.push(current.trim().to_owned());
    }
    segments
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;
