// Responsibility: The geometry grammars — `shape=` and `transform=` — parsed once into specs the
// proc macro renders and `Shape`/`Transform` read through their own `FromStr`.

//! The two geometry grammars, in one module because they share one tokenizer and one error voice.
//!
//! ```text
//! shape="rect"
//! shape="rounded 8"
//! shape="rounded 4 8 16 8"          // tl tr br bl
//! shape="squircle 12"               // exponent 4.0
//! shape="squircle 12 5"
//!
//! transform="translate 4pt 8pt scale 1.2"
//! transform="rotate 12"
//! ```
//!
//! A transform is a **list of ops applied left to right**: `translate 4pt 8pt scale 1.2` moves the box
//! and then scales it about the origin, so each later op is the outer transform. The list is kept
//! as written here and folded by each consumer, because the fold is where the matrix type lives.
//!
//! Three decisions the grammar makes so no consumer has to repeat them:
//!
//! - A `px` suffix is accepted on every length. Each of these is painted or a distance, never a
//!   laid-out size, so the suffix is a spelling a stylesheet-trained author will reach for — and a
//!   transform that refused it would be the one place their habit failed.
//! - `translate` fills a missing y with `0`, which is CSS's `translate(tx)`. The unconditionally
//!   indexed second number here is what *panicked the proc macro* on `transform="translate 4pt"`.
//! - `scale 1.2` is uniform: both axes get the one number, filled in here rather than by each
//!   reader.
//!
//! `skew` is refused by name: the matrix type has no skew yet, and refusing it with the reason is
//! what keeps it from silently parsing as something else.

use super::error::{Error, Result};
use super::length::{self, MeasureError};
use super::text;
use super::Finite;

/// A parsed clip shape.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Shape {
    /// `rect` — no radii.
    Rect,
    /// `rounded r` or `rounded tl tr br bl`, in that order.
    Rounded([f32; 4]),
    /// `squircle r [exponent]`, the exponent already defaulted.
    Squircle {
        /// The corner radius.
        radius: f32,
        /// The superellipse exponent: `2.0` is a circle, `4.0` the classic squircle.
        exponent: f32,
    },
}

/// The exponent `squircle r` means when the author writes no exponent.
pub const SQUIRCLE_EXPONENT: f32 = 4.0;

/// One transform op, as written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TransformOp {
    /// `translate x [y]`, the y already defaulted to `0`.
    Translate {
        /// Horizontal offset.
        x: f32,
        /// Vertical offset.
        y: f32,
    },
    /// `scale s [sy]`, the second scale already defaulted to the first.
    Scale {
        /// Horizontal scale.
        sx: f32,
        /// Vertical scale.
        sy: f32,
    },
    /// `rotate degrees`.
    Rotate {
        /// Clockwise rotation in degrees.
        degrees: f32,
    },
}

/// Parses a `shape=` value.
pub fn parse_shape(input: &str) -> Result<Shape> {
    let raw = input.trim();
    let tokens = words(raw);
    let Some(&(name_at, name)) = tokens.first() else {
        return Err(Error::new(0, "expected a shape: `rect`, `rounded r…`, or `squircle r [exponent]`"));
    };
    let word = text::normalize(name);
    let numbers = &tokens[1..];
    match word.as_str() {
        "rect" => match numbers.is_empty() {
            true => Ok(Shape::Rect),
            false => Err(Error::new(
                name_at,
                "`rect` takes no numbers — write `rounded r` for a corner radius",
            )),
        },
        "rounded" => match numbers.len() {
            1 => {
                let radius = length(numbers[0], "a corner radius")?;
                Ok(Shape::Rounded([radius; 4]))
            }
            4 => {
                let mut radii = [0.0; 4];
                for (slot, token) in radii.iter_mut().zip(numbers) {
                    *slot = length(*token, "a corner radius")?;
                }
                Ok(Shape::Rounded(radii))
            }
            _ => Err(Error::new(
                name_at,
                "`rounded` takes one radius or four (`tl tr br bl`)",
            )),
        },
        "squircle" => {
            let Some(&(at, radius)) = numbers.first() else {
                return Err(Error::new(name_at, "`squircle` needs a radius"));
            };
            let radius = length((at, radius), "a radius")?;
            // An exponent is a *ratio* — `2` is a circle, `4` the classic squircle — so it is not a
            // length and takes no unit. `squircle 12pt 4` is the spelling.
            let exponent = match numbers.get(1) {
                Some((at, token)) => text::number(token)
                    .map(Finite::get)
                    .ok_or_else(|| Error::new(*at, format!("`{token}` is not an exponent")))?,
                None => SQUIRCLE_EXPONENT,
            };
            if numbers.len() > 2 {
                return Err(Error::new(
                    name_at,
                    "`squircle` takes a radius and an optional exponent",
                ));
            }
            Ok(Shape::Squircle { radius, exponent })
        }
        _ => Err(Error::new(
            name_at,
            format!(
                "`{name}` is not a shape: write `rect`, `rounded r`, `rounded tl tr br bl`, \
                 or `squircle r [exponent]`"
            ),
        )),
    }
}

/// Parses a `transform=` value into its ops, in the order they apply.
pub fn parse_transform(input: &str) -> Result<Vec<TransformOp>> {
    let raw = input.trim();
    let tokens = words(raw);
    if tokens.is_empty() {
        return Err(Error::new(0, "expected a transform: `translate x y`, `scale s`, `rotate deg`"));
    }
    let mut ops = Vec::new();
    let mut rest: &[(usize, &str)] = &tokens;
    while let Some(&(at, name)) = rest.first() {
        rest = &rest[1..];
        let word = text::normalize(name);
        // Operands are taken greedily, so `scale 1.2 0.8` is `sx sy` and `scale 1.2` is uniform. The
        // count is *shaped* rather than parsed, so a token whose unit is wrong is reported by the door
        // that knows why instead of reading as a missing operand.
        let arity = match word.as_str() {
            "rotate" => 1,
            "translate" | "scale" => rest
                .iter()
                .take(2)
                .take_while(|(_, token)| numeric_shaped(token))
                .count(),
            "skew" => {
                return Err(Error::new(
                    at,
                    "`skew` needs a `Transform` skew, and the matrix has none yet",
                ))
            }
            _ => {
                return Err(Error::new(
                    at,
                    format!("`{name}` is not a transform op — write `translate`, `scale`, or `rotate`"),
                ))
            }
        };
        if rest.len() < arity {
            return Err(Error::new(at, format!("`{name}` takes numbers")));
        }
        let numbers = &rest[..arity];
        rest = &rest[arity..];
        let value = |(offset, token): &(usize, &str)| -> Result<f32> {
            number(token).ok_or_else(|| Error::new(*offset, format!("`{token}` is not a number")))
        };
        let offset = |(offset, token): &(usize, &str)| -> Result<f32> {
            length((*offset, token), "an offset")
        };
        ops.push(match word.as_str() {
            "rotate" => TransformOp::Rotate {
                degrees: value(&numbers[0])?,
            },
            // A translation is a *length* — it moves a box in the layout's own space — while a scale
            // factor and an angle are not, so only these two operands read the length door.
            "translate" => TransformOp::Translate {
                x: offset(&numbers[0])?,
                // CSS's one-number `translate(tx)`: the y is zero, never an index past the end.
                y: match numbers.get(1) {
                    Some(y) => offset(y)?,
                    None => 0.0,
                },
            },
            _ => {
                let sx = value(&numbers[0])?;
                let sy = match numbers.get(1) {
                    Some(sy) => value(sy)?,
                    None => sx,
                };
                TransformOp::Scale { sx, sy }
            }
        });
    }
    Ok(ops)
}

/// The value's words, whitespace- or comma-separated, with their byte offsets.
fn words(raw: &str) -> Vec<(usize, &str)> {
    text::tokens(raw, &[','])
}

/// A length token: a radius, an offset. Laid out, so it states `pt` — and `px` is refused.
///
/// Both refusals the unit model words are passed through as it words them: a radius that states no
/// unit and a radius that states a device one are the same sentence wherever an author meets them.
fn length(token: (usize, &str), expected: &str) -> Result<f32> {
    let (at, token) = token;
    match length::laid_out(token) {
        Ok(points) => Ok(points),
        Err(error @ (MeasureError::NoUnit | MeasureError::DeviceUnitOnLayout)) => {
            Err(length::refusal(error, token, expected))
        }
        Err(_) => Err(Error::new(at, format!("`{token}` is not {expected}"))),
    }
}

/// Whether a token is *shaped* like a number — a leading digit or sign. The arity count before any
/// unit is judged.
fn numeric_shaped(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_digit() || matches!(first, '-' | '+' | '.'))
}

/// A finite number, or `None` — the door for what is *not* a length: a scale factor, an exponent, an
/// angle. A unit here is a mistake, not a length in disguise, so the suffix is not stripped.
fn number(token: &str) -> Option<f32> {
    text::number(token.trim()).map(Finite::get)
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
