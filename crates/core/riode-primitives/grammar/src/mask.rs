// Responsibility: The mask-expression grammar — terms over box/ellipse/band combined by words —
// parsed once into a `Spec` the proc macro renders and the mask primitives build.

//! The mask expression: a first term, then any number of `<combinator> <term>` pairs.
//!
//! ```text
//! mask="box(24)"
//! mask="box(24, 8) minus band(45, 40)"
//! mask="ellipse and box(4)"
//! ```
//!
//! The combinators are **words** — `plus` (union), `and` (intersect), `minus` (subtract) — because
//! `|` is taken by Rust inside a macro body, and an operator would need the parentheses this grammar
//! exists to avoid. `union`/`intersect`/`subtract` are accepted as the long spellings.
//!
//! The terms follow CSS `clip-path`'s shapes where it has one: `box(radius[, feather])`,
//! `ellipse([feather])`, and `band(angle, width[, feather])` — a rotated stripe, which CSS spells
//! with an inset polygon. The feather is the edge's softness and is optional everywhere; `None` means
//! the stage's own default (one device pixel), which is why it is not filled in here.
//!
//! Composition is left to right: each pair folds into what came before, so
//! `box(4) minus band(…, …) and ellipse` subtracts the band from the box and then intersects the
//! result with the ellipse. Each shape's arity is checked once, here, so a renderer never has to ask
//! how many arguments `band` takes.

use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::Finite;

/// One mask shape, as written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Term {
    /// `box(radius[, feather])` — a rounded rectangle.
    Box {
        /// Corner radius in logical px.
        radius: f32,
        /// Edge softness, when one was written.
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
            "expected a mask: terms over `box`, `ellipse`, `band`",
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
            "expected a mask term: `box(…)`, `ellipse(…)`, or `band(…)`",
        )
    })?;
    let shape = term_kind(word);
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
        _ => None,
    }
}

/// A term from its shape word and arguments, with that shape's arity applied.
fn build(shape: Option<&str>, word: &str, at: usize, args: Vec<(usize, &str)>) -> Result<Term> {
    match shape {
        Some("box") => {
            let mut numbers = numbers(&args, at, "box", 1, 2)?;
            Ok(Term::Box {
                radius: numbers.remove(0),
                feather: numbers.pop(),
            })
        }
        Some("ellipse") => {
            let mut numbers = numbers(&args, at, "ellipse", 0, 1)?;
            Ok(Term::Ellipse {
                feather: numbers.pop(),
            })
        }
        Some(_) => {
            let mut numbers = numbers(&args, at, "band", 2, 3)?;
            let angle = numbers.remove(0);
            let width = numbers.remove(0);
            Ok(Term::Band {
                angle,
                width,
                feather: numbers.pop(),
            })
        }
        None => Err(Error::new(
            at,
            format!("`{word}` is not a mask shape: write `box`, `ellipse`, or `band`"),
        )),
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
