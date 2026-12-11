// Responsibility: The filter grammar — the CSS filter-function list, parsed once into the functions
// it names, which the proc macro renders as a `ColorMatrix` chain and `ColorMatrix::from_str` reads.

//! The CSS `filter` colour-function list.
//!
//! ```text
//! filter="none"
//! filter="saturate 0.5"
//! filter="grayscale, saturate 0.5, hue-rotate 90deg"
//! ```
//!
//! One member per comma-separated piece; a member is a function name and at most one number. The
//! list applies **left to right**, the way CSS means `filter: a b`: the first member is applied to
//! the pixel and each later member to the result, so the *last* member is the outermost matrix.
//!
//! The vocabulary is one word per constructor of `ColorMatrix`: `saturate n`, `brightness n`,
//! `contrast n`, `invert n`, `hue-rotate ndeg`, `grayscale`, and `none` — the identity, which is a
//! valid value because a filter an app switches off should not have to be an `Option`.
//!
//! Two spellings are CSS's, not this grammar's additions: the `deg` unit on `hue-rotate` (the only
//! function whose argument carries a unit) and the hyphen in its name, which `text::normalize`
//! makes equivalent to the `_` a Rust author reaches for.
//!
//! This module returns functions, not matrices: `ColorMatrix` lives downstream of `riode-core`, and
//! a parser that named it could not be linked by the macro crate. Both consumers render the same
//! list — the attribute during expansion, `ColorMatrix::from_str` at run time.

use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::Finite;

/// One member of a filter list, as written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Function {
    /// `none` — leaves every channel as it is.
    Identity,
    /// `grayscale` — every pixel to its luma.
    Grayscale,
    /// `saturate n` — `0` is grayscale, `1` unchanged.
    Saturate(f32),
    /// `brightness n` — `1` unchanged, `0` black.
    Brightness(f32),
    /// `contrast n` — `1` unchanged, less than `1` flattens.
    Contrast(f32),
    /// `invert n` — `0` unchanged, `1` fully inverted.
    Invert(f32),
    /// `hue-rotate ndeg` — the rotation in degrees, the CSS unit already stripped.
    HueRotate(f32),
}

/// Parses a filter list into its members, in the order they apply.
///
/// A list that names nothing is an error: an empty filter is `none`, and saying so is cheaper than
/// silently leaving the stage out.
pub fn parse(input: &str) -> Result<Vec<Function>> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::new(0, "expected a filter: `none` or a list like `saturate 0.5`"));
    }
    let mut members = Vec::new();
    // Split on commas by hand rather than with `text::tokens`: the kit always splits on whitespace
    // too, and a member is a *phrase* — `saturate 0.5` is one member of two words. The running
    // offset is what lets an error point at the member rather than at the whole list.
    let mut at = 0;
    for member in raw.split(',') {
        let trimmed = member.trim();
        members.push(member_function(trimmed, at + member.len() - member.trim_start().len())?);
        at += member.len() + 1;
    }
    if members.is_empty() {
        return Err(Error::new(0, "expected a filter: `none` or a list like `saturate 0.5`"));
    }
    Ok(members)
}

/// One comma-separated member: a name and at most one number.
fn member_function(member: &str, at: usize) -> Result<Function> {
    let words = text::tokens(member, &[]);
    let Some((name_at, name)) = words.first().copied() else {
        return Err(Error::new(at, "an empty filter member"));
    };
    if words.len() > 2 {
        return Err(Error::new(
            at + name_at,
            format!("`{}` takes a name and at most one number", member.trim()),
        ));
    }
    let argument = words.get(1).map(|(offset, token)| (at + name_at + offset, *token));
    let word = text::normalize(name);
    // The functions that take no number say so by name when one arrives: `grayscale 0.5` is CSS's
    // amount form, and the point of the message is that this stage spells it as `saturate`.
    let none_taking = |function: Function| match argument {
        Some((offset, _)) => Err(Error::new(
            offset,
            format!("`{word}` takes no number — write `none`, `grayscale`, or `saturate n`"),
        )),
        None => Ok(function),
    };
    match word.as_str() {
        "none" => none_taking(Function::Identity),
        "grayscale" => none_taking(Function::Grayscale),
        "saturate" => number(argument, &word, at).map(Function::Saturate),
        "brightness" => number(argument, &word, at).map(Function::Brightness),
        "contrast" => number(argument, &word, at).map(Function::Contrast),
        "invert" => number(argument, &word, at).map(Function::Invert),
        "hue-rotate" => match argument {
            // The CSS unit is stripped here, case-insensitively, so neither consumer has to know it
            // exists and `90DEG` is the same angle as `90deg`.
            Some((offset, token)) => {
                let lowered = token.to_ascii_lowercase();
                let stripped = lowered.strip_suffix("deg").unwrap_or(&lowered).trim();
                text::number(stripped).map(Finite::get).map(Function::HueRotate).ok_or_else(|| {
                    Error::new(offset, format!("`{token}` is not an angle — `hue-rotate ndeg`"))
                })
            }
            None => Err(Error::new(at, "`hue-rotate` needs a number".to_string())),
        },
        _ => Err(Error::new(
            at + name_at,
            format!(
                "`{name}` is not a filter function: write `saturate n`, `grayscale`, \
                 `brightness n`, `contrast n`, `invert n`, `hue-rotate ndeg`, or `none`"
            ),
        )),
    }
}

/// The member's number, or the message naming the word it belongs to.
fn number(argument: Option<(usize, &str)>, word: &str, at: usize) -> Result<f32> {
    match argument {
        Some((offset, token)) => text::number(token).map(Finite::get).ok_or_else(|| {
            Error::new(offset, format!("`{token}` is not a number — `{word} n`"))
        }),
        None => Err(Error::new(at, format!("`{word}` needs a number"))),
    }
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
