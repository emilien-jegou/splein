// Responsibility: The mask-expression grammar — terms over box/ellipse/band/polygon combined by
// words — parsed once into a `Spec` the proc macro renders and the mask primitives build.

//! The mask expression: a first term, then any number of `<combinator> <term>` pairs.
//!
//! ```text
//! mask="box(24)"
//! mask="box(24, 8) minus band(45, 40)"
//! mask="ellipse and box(4)"
//! mask="polygon(50% 0%, 100% 38%, 81% 100%, 19% 100%, 0% 38%)"
//! ```
//!
//! The combinators are **words** — `plus` (union), `and` (intersect), `minus` (subtract) — because
//! `|` is taken by Rust inside a macro body, and an operator would need the parentheses this grammar
//! exists to avoid. `union`/`intersect`/`subtract` are accepted as the long spellings.
//!
//! The terms follow CSS `clip-path`'s shapes where it has one: `box(radius[, feather])`,
//! `ellipse([feather])`, `band(angle, width[, feather])` — a rotated stripe, which CSS spells with
//! an inset polygon — and `polygon(x y, …)`, which is CSS's own spelling with the `%` optional. The
//! feather is the edge's softness and is optional everywhere; `None` means the stage's own default
//! (one device pixel), which is why it is not filled in here.
//!
//! A polygon's points are percentages of the box, never lengths: a mask has no size of its own, so
//! a corner stated in px would not follow a resize. That is also why a polygon carries no feather —
//! its edge is the coverage ramp's one device pixel, and an outline that wants a wider edge is
//! asking for a different shape rather than a softer one.
//!
//! Composition is left to right: each pair folds into what came before, so
//! `box(4) minus band(…, …) and ellipse` subtracts the band from the box and then intersects the
//! result with the ellipse. Each shape's arity is checked once, here, so a renderer never has to ask
//! how many arguments `band` takes.

use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::Finite;

/// The most points a polygon mask carries.
///
/// A stage's parameters are uniform lanes, so the count is fixed by the shader that reads them, not
/// by the author: twenty-four points is twelve lanes of corners plus one for the count itself.
/// Twenty-four is what a rounded silhouette costs when its corners are approximated by hand (five
/// points each), and it is more than any mark the vocabulary ships needs.
pub const MAX_POINTS: usize = 24;

/// One corner of a polygon mask, in percent of the node's box.
///
/// Percent, not px, for the reason a mask has no size of its own: the box it cuts is the only thing
/// that knows how big the shape is, so a corner stated in px would not follow a resize or a zoom.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Point {
    /// Across the box, `0` at its left edge and `100` at its right.
    pub x: f32,
    /// Down the box, `0` at its top edge and `100` at its bottom.
    pub y: f32,
}

/// One mask shape, as written.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    /// `box(radius[, feather])` — a rounded rectangle.
    Box {
        /// Corner radius: logical px, or a percentage of the box's short side when `relative`.
        radius: f32,
        /// Whether the radius was written as a percentage, and therefore follows the box.
        ///
        /// The unit is the grammar's business because it is written there: `box(60)` is sixty points
        /// and `box(30%)` is three tenths of the box, and a shape that kept the first through a
        /// resize pinches at the corners while the second does not.
        relative: bool,
        /// Edge softness, when one was written. Always logical px — an edge width that scaled with
        /// the box would be a different edge.
        feather: Option<f32>,
    },
    /// `ellipse([feather])` — the inscribed ellipse.
    Ellipse {
        /// Edge softness, when one was written.
        feather: Option<f32>,
    },
    /// `band(angle, width[, feather])` — a stripe at `angle` degrees.
    Band {
        /// The stripe's angle in degrees.
        angle: f32,
        /// The stripe's width in logical px.
        width: f32,
        /// Edge softness, when one was written.
        feather: Option<f32>,
    },
    /// `polygon(x y, x y, …)` — a closed outline through its corners, in percent of the box.
    ///
    /// The one term with no feather: its edge is soft by exactly the one device pixel the coverage
    /// ramp gives it, and a polygon that wants a wider edge is asking for a different shape.
    Polygon {
        /// The corners, in the order they are joined, the last one closing back to the first.
        points: Vec<Point>,
    },
    /// `stroke(width, x y, x y, …)` — a pen drawn along an open path, in percent of the box.
    ///
    /// A stroke is not a polygon with a hole in it: its distance is to a *segment*, not to an area,
    /// and that is also why its caps and joins are round without being asked for — a capsule per
    /// segment covers both. The width is a percentage for the same reason a corner is: a pen that
    /// kept its points through a resize would draw a thinner mark on a bigger box.
    Stroke {
        /// Pen width, percent of the box's short side.
        width: f32,
        /// The path's points, in the order the pen visits them. Two is a line; more is a polyline.
        points: Vec<Point>,
    },
    /// `dots(pitch, radius[, x, y])` — a lattice of discs, in logical px.
    ///
    /// The one term whose numbers are screen distances rather than fractions of the box, and for the
    /// reason a camera gives: a dot grid's pitch is the projection of a world step, and its phase is
    /// the projection of a world point. Both are pixels before this grammar sees them, and a lattice
    /// that scaled with its box would be a pattern rather than a grid.
    Dots {
        /// Spacing between dots, logical px.
        pitch: f32,
        /// Each dot's radius, logical px.
        radius: f32,
        /// Where the lattice's origin sits, logical px from the box's centre.
        offset: Option<(f32, f32)>,
    },
    /// `inset(top right bottom left[, radius])` — a rounded box inside a box, in percent.
    ///
    /// The one term that carries its own rect: a silhouette whose body is a fraction of the box it
    /// paints in (a speech bubble above its tail) has no other way to say so, and the percentages
    /// are CSS `inset()`'s. The radius is a percentage of the box's short side, like `box(30%)`.
    Inset {
        /// How far in from each edge, clockwise from the top.
        edges: [f32; 4],
        /// Corner radius, when one was written.
        radius: Option<f32>,
    },
}

/// How a term combines with everything before it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// `plus` / `union` — the covered area grows.
    Union,
    /// `and` / `intersect` — the covered area is limited to both.
    Intersect,
    /// `minus` / `subtract` — the term's area is cut out.
    Subtract,
}

/// A parsed mask expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// The term the mask starts from.
    pub first: Term,
    /// The terms folded into it, in the order they apply.
    pub rest: Vec<(Op, Term)>,
}

/// Parses a `mask=` value.
pub fn parse(input: &str) -> Result<Spec> {
    let raw = input.trim();
    let found = tokens(raw);
    if found.is_empty() {
        return Err(Error::new(
            0,
            "expected a mask: terms over `box`, `ellipse`, `band`, `polygon`, `stroke`, `inset`, `dots`",
        ));
    }
    let mut cursor = Cursor {
        tokens: &found,
        at: 0,
    };
    let first = term(&mut cursor)?;
    let mut rest = Vec::new();
    while let Some((at, word)) = cursor.peek() {
        let op = combination(word).ok_or_else(|| {
            Error::new(
                at,
                format!("`{word}` is not a mask combinator — write `plus`, `minus`, or `and`"),
            )
        })?;
        cursor.next();
        rest.push((op, term(&mut cursor)?));
    }
    Ok(Spec { first, rest })
}

/// Words, with `(`, `)` and `,` as tokens of their own.
///
/// Not `text::tokens`: the kit splits on whitespace and drops the separator, which is right for a
/// grammar of values and wrong for one with parentheses — `box(24, 8)` has to arrive as
/// `box` `(` `24` `,` `8` `)` or the argument lists are unknowable.
fn tokens(raw: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    for (at, found_char) in raw.char_indices() {
        let punctuation = matches!(found_char, '(' | ')' | ',');
        if punctuation || found_char.is_whitespace() {
            if let Some(from) = start.take() {
                found.push((from, &raw[from..at]));
            }
            if punctuation {
                found.push((at, &raw[at..at + found_char.len_utf8()]));
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(from) = start {
        found.push((from, &raw[from..]));
    }
    found
}

/// The tokens left to read, and how far the parser has got.
struct Cursor<'a> {
    tokens: &'a [(usize, &'a str)],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<(usize, &'a str)> {
        self.tokens.get(self.at).copied()
    }

    fn next(&mut self) -> Option<(usize, &'a str)> {
        let found = self.peek();
        if found.is_some() {
            self.at += 1;
        }
        found
    }
}

/// One term: a shape word and its parenthesised arguments.
fn term(cursor: &mut Cursor<'_>) -> Result<Term> {
    let (at, word) = cursor.next().ok_or_else(|| {
        Error::new(
            0,
            "expected a mask term: `box(…)`, `ellipse(…)`, `band(…)`, `polygon(…)`, `stroke(…)`, `inset(…)`, `dots(…)`",
        )
    })?;
    let shape = term_kind(word);
    // A polygon is the one term whose arguments are points rather than a list of numbers, so its
    // commas group and cannot be discarded the way `arguments` discards them.
    if shape == Some("polygon") {
        return polygon(at, points(cursor, at)?);
    }
    // A stroke is points with a width in front of them, so its commas group like a polygon's.
    if shape == Some("stroke") {
        return stroke(at, points(cursor, at)?);
    }
    // `ellipse` is the one shape whose parentheses are optional: `ellipse` alone is the whole term.
    let omitted = shape == Some("ellipse") && cursor.peek().map(|(_, token)| token) != Some("(");
    let args = match omitted {
        true => Vec::new(),
        false => arguments(cursor, at)?,
    };
    build(shape, word, at, args)
}

/// The shape a word names, or `None` when it names nothing this grammar knows.
fn term_kind(word: &str) -> Option<&'static str> {
    match text::normalize(word).as_str() {
        "box" => Some("box"),
        "ellipse" => Some("ellipse"),
        "band" => Some("band"),
        "polygon" => Some("polygon"),
        "stroke" => Some("stroke"),
        "inset" => Some("inset"),
        "dots" => Some("dots"),
        _ => None,
    }
}

/// A polygon term from its comma-separated point groups.
fn polygon(at: usize, groups: Vec<Vec<(usize, &str)>>) -> Result<Term> {
    if groups.len() < 3 || groups.len() > MAX_POINTS {
        return Err(Error::new(
            at,
            format!(
                "`polygon` takes 3 to {MAX_POINTS} points and got {}",
                groups.len()
            ),
        ));
    }
    let mut found = Vec::with_capacity(groups.len());
    for group in groups {
        if group.len() != 2 {
            return Err(Error::new(
                at,
                format!(
                    "each `polygon` point is a pair `x y` and this one has {} numbers",
                    group.len()
                ),
            ));
        }
        found.push(Point {
            x: percent(group[0].0, group[0].1)?,
            y: percent(group[1].0, group[1].1)?,
        });
    }
    Ok(Term::Polygon { points: found })
}

/// A `box` radius: points, or a percentage of the box's short side when it carries a `%`.
fn length((at, token): (usize, &str)) -> Result<(f32, bool)> {
    let relative = token.ends_with('%');
    let value = percent(at, token)?;
    Ok((value, relative))
}

/// A length in logical px, refusing a percentage by name.
///
/// The refusal is the point: `dots(5%, 1)` would parse as a number and scatter the lattice as the box
/// resized, which is a different thing wearing the same spelling.
fn length_px((at, token): (usize, &str), what: &str) -> Result<f32> {
    if token.ends_with('%') {
        return Err(Error::new(
            at,
            format!("{what} is a screen distance: write logical px, not a percentage"),
        ));
    }
    percent(at, token)
}

/// A stroke term: a width, then the path's points.
fn stroke(at: usize, groups: Vec<Vec<(usize, &str)>>) -> Result<Term> {
    let (width, points) = groups
        .split_first()
        .ok_or_else(|| Error::new(at, "`stroke` takes a width and at least two points"))?;
    if width.len() != 1 {
        return Err(Error::new(
            at,
            format!("`stroke` takes one width and got {} numbers", width.len()),
        ));
    }
    if points.len() < 2 || points.len() > MAX_POINTS {
        return Err(Error::new(
            at,
            format!(
                "`stroke` takes 2 to {MAX_POINTS} points and got {}",
                points.len()
            ),
        ));
    }
    let mut found = Vec::with_capacity(points.len());
    for group in points {
        if group.len() != 2 {
            return Err(Error::new(
                at,
                format!(
                    "each `stroke` point is a pair `x y` and this one has {} numbers",
                    group.len()
                ),
            ));
        }
        found.push(Point {
            x: percent(group[0].0, group[0].1)?,
            y: percent(group[1].0, group[1].1)?,
        });
    }
    Ok(Term::Stroke {
        width: percent(width[0].0, width[0].1)?,
        points: found,
    })
}

/// A number, with a `%` allowed on it.
///
/// A bare number is a percentage, because a corner of a mask has nothing else to be relative to —
/// `polygon(50 0, …)` and `polygon(50% 0%, …)` are the same outline, and CSS's own spelling is the
/// one with the sign.
fn percent(at: usize, token: &str) -> Result<f32> {
    let bare = token.strip_suffix('%').unwrap_or(token);
    text::number(bare)
        .map(Finite::get)
        .ok_or_else(|| Error::new(at, format!("`{token}` is not a number")))
}

/// A term from its shape word and arguments, with that shape's arity applied.
fn build(shape: Option<&str>, word: &str, at: usize, args: Vec<(usize, &str)>) -> Result<Term> {
    match shape {
        Some("box") => {
            if args.is_empty() || args.len() > 2 {
                return Err(Error::new(
                    at,
                    format!(
                        "`box` takes a radius and an optional feather and got {} arguments",
                        args.len()
                    ),
                ));
            }
            let (radius, relative) = length(args[0])?;
            let feather = match args.get(1) {
                Some((token_at, token)) => {
                    if token.ends_with('%') {
                        return Err(Error::new(
                            *token_at,
                            "a `box` feather is a length: an edge width that scaled with the box \
                             would be a different edge",
                        ));
                    }
                    Some(percent(*token_at, token)?)
                }
                None => None,
            };
            Ok(Term::Box {
                radius,
                relative,
                feather,
            })
        }
        Some("ellipse") => {
            let mut numbers = numbers(&args, at, "ellipse", 0, 1)?;
            Ok(Term::Ellipse {
                feather: numbers.pop(),
            })
        }
        Some("band") => {
            let mut numbers = numbers(&args, at, "band", 2, 3)?;
            let angle = numbers.remove(0);
            let width = numbers.remove(0);
            Ok(Term::Band {
                angle,
                width,
                feather: numbers.pop(),
            })
        }
        Some("dots") => {
            // Lengths, not percentages: a pitch and a phase are where a camera put them, and a
            // fraction of the box would resample the lattice every time the box resized.
            if args.len() != 2 && args.len() != 4 {
                return Err(Error::new(
                    at,
                    format!(
                        "`dots` takes a pitch and a radius, then an optional phase `x, y`, and got {} numbers",
                        args.len()
                    ),
                ));
            }
            let pitch = length_px(args[0], "a `dots` pitch")?;
            let radius = length_px(args[1], "a `dots` radius")?;
            let offset = match args.len() {
                4 => Some((
                    length_px(args[2], "a `dots` phase")?,
                    length_px(args[3], "a `dots` phase")?,
                )),
                _ => None,
            };
            Ok(Term::Dots {
                pitch,
                radius,
                offset,
            })
        }
        Some("inset") => {
            // Percentages, like its CSS twin and like every other corner in this grammar: an edge
            // stated in px would not follow the box it insets.
            if args.len() < 4 || args.len() > 5 {
                return Err(Error::new(
                    at,
                    format!(
                        "`inset` takes 4 or 5 numbers and got {}",
                        args.len()
                    ),
                ));
            }
            let mut edges = [0.0; 4];
            for (slot, (token_at, token)) in edges.iter_mut().zip(&args[..4]) {
                *slot = percent(*token_at, token)?;
            }
            let radius = match args.get(4) {
                Some((token_at, token)) => Some(percent(*token_at, token)?),
                None => None,
            };
            Ok(Term::Inset { edges, radius })
        }
        Some(_) => Err(Error::new(
            at,
            "`polygon` and `stroke` take points, not a number list: `polygon(50 0, 100 38)`",
        )),
        None => Err(Error::new(
            at,
            format!(
                "`{word}` is not a mask shape: write `box`, `ellipse`, `band`, `polygon`, `stroke`, `inset`, or `dots`"
            ),
        )),
    }
}

/// Reads `(a b, c d, …)` as one group of numbers per comma.
///
/// [`arguments`] flattens the commas away, which is right for a number list and destroys the only
/// thing that says where one point ends and the next begins.
fn points<'a>(cursor: &mut Cursor<'a>, at: usize) -> Result<Vec<Vec<(usize, &'a str)>>> {
    if cursor.next().map(|(_, token)| token) != Some("(") {
        return Err(Error::new(at, "expected `(` after the shape word"));
    }
    let mut groups = Vec::new();
    let mut group = Vec::new();
    loop {
        let Some((token_at, token)) = cursor.next() else {
            return Err(Error::new(at, "expected `)` — the argument list is not closed"));
        };
        match token {
            ")" => {
                if !group.is_empty() {
                    groups.push(group);
                }
                return Ok(groups);
            }
            "," => {
                if !group.is_empty() {
                    groups.push(std::mem::take(&mut group));
                }
            }
            _ => group.push((token_at, token)),
        }
    }
}

/// Reads `(a, b, …)` and returns its arguments in order.
fn arguments<'a>(cursor: &mut Cursor<'a>, at: usize) -> Result<Vec<(usize, &'a str)>> {
    if cursor.next().map(|(_, token)| token) != Some("(") {
        return Err(Error::new(at, "expected `(` after the shape word"));
    }
    let mut args = Vec::new();
    loop {
        let Some((token_at, token)) = cursor.next() else {
            return Err(Error::new(at, "expected `)` — the argument list is not closed"));
        };
        match token {
            ")" => return Ok(args),
            "," => {}
            _ => args.push((token_at, token)),
        }
    }
}

/// A term's arguments as numbers, refusing an arity its shape does not have.
///
/// One check for all three shapes: a renderer that had to count arguments before trusting them would
/// be a second place the grammar could disagree with itself.
fn numbers(args: &[(usize, &str)], at: usize, shape: &str, min: usize, max: usize) -> Result<Vec<f32>> {
    if args.len() < min || args.len() > max {
        let expected = match max - min {
            0 => format!("{max}"),
            1 => format!("{min} or {max}"),
            _ => format!("{min}, {}, … or {max}", min + 1),
        };
        return Err(Error::new(
            at,
            format!("`{shape}` takes {expected} numbers and got {}", args.len()),
        ));
    }
    args.iter()
        .map(|(token_at, token)| {
            text::number(token)
                .map(Finite::get)
                .ok_or_else(|| Error::new(*token_at, format!("`{token}` is not a number")))
        })
        .collect()
}

/// The combinator a word names.
fn combination(word: &str) -> Option<Op> {
    match text::normalize(word).as_str() {
        "plus" | "union" => Some(Op::Union),
        "and" | "intersect" => Some(Op::Intersect),
        "minus" | "subtract" => Some(Op::Subtract),
        _ => None,
    }
}

#[cfg(test)]
#[path = "mask_tests.rs"]
mod tests;
