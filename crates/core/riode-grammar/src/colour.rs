// Responsibility: The colour grammar — the six names and the four hex widths — parsed once into a
// `Spec` that the macro renders as tokens and `Color::from_str` renders as a value.

//! One colour, one parser.
//!
//! The spellings are the six words (`transparent`, `black`, `white`, `red`, `green`, `blue`) and
//! every hex width CSS accepts: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`. The three- and four-digit
//! forms are expanded here rather than at either consumer, so no caller has to remember that `#abc`
//! is `#aabbcc`.
//!
//! This type names no `Color` and emits no tokens: it is the agreement, and both consumers render
//! it. Before it existed, `fill="white"` was parsed in the macro crate and
//! `Color::from_str("white")` in core — two readers of one vocabulary, which is the shape of bug
//! the whole grammar layer exists to remove.

use super::error::{Error, Result};

/// The colour words, in the order the error message lists them.
pub const NAMES: [&str; 6] = ["transparent", "black", "white", "red", "green", "blue"];

/// A colour named by a word.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// Fully transparent — the absence of paint.
    Transparent,
    /// `#000000`.
    Black,
    /// `#ffffff`.
    White,
    /// `#ff0000`.
    Red,
    /// `#00ff00`.
    Green,
    /// `#0000ff`.
    Blue,
}

impl Named {
    /// A named colour from its word, case-insensitive.
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "transparent" => Some(Self::Transparent),
            "black" => Some(Self::Black),
            "white" => Some(Self::White),
            "red" => Some(Self::Red),
            "green" => Some(Self::Green),
            "blue" => Some(Self::Blue),
            _ => None,
        }
    }
}

/// A colour written in hex, already expanded to six or eight digits.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Hex {
    /// `0xRRGGBB` when [`Hex::has_alpha`] is false, `0xRRGGBBAA` when it is true.
    pub value: u32,
    /// Whether the last byte is an alpha channel rather than part of the blue channel.
    pub has_alpha: bool,
}

impl Hex {
    /// The four channels as `0..=255`, alpha `255` when the spelling carried none.
    pub fn channels(self) -> (u8, u8, u8, u8) {
        let (r, g, b, a) = if self.has_alpha {
            (
                (self.value >> 24) & 0xff,
                (self.value >> 16) & 0xff,
                (self.value >> 8) & 0xff,
                self.value & 0xff,
            )
        } else {
            (
                (self.value >> 16) & 0xff,
                (self.value >> 8) & 0xff,
                self.value & 0xff,
                0xff,
            )
        };
        (r as u8, g as u8, b as u8, a as u8)
    }
}

/// A parsed colour.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    /// One of the six words.
    Named(Named),
    /// A hex value.
    Hex(Hex),
}

/// Parses one colour: a name, or `#` followed by three, four, six or eight hex digits.
pub fn parse(input: &str) -> Result<Spec> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::new(0, format!("expected a colour: a name ({}) or a hex value like `#RRGGBB`", vocabulary())));
    }
    if let Some(named) = Named::parse(trimmed) {
        return Ok(Spec::Named(named));
    }
    let Some(hex) = trimmed.strip_prefix('#') else {
        return Err(Error::new(
            0,
            format!(
                "`{trimmed}` is not a colour: use a name ({}) or a hex value like `#RRGGBB`",
                vocabulary()
            ),
        ));
    };
    // Three and four digits are the shorthand every stylesheet accepts, so each digit doubles:
    // `#abc` is `#aabbcc` and `#abcd` is `#aabbccdd`.
    let expanded = if matches!(hex.len(), 3 | 4) {
        hex.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        hex.to_string()
    };
    let value = u32::from_str_radix(&expanded, 16)
        .ok()
        .filter(|_| matches!(expanded.len(), 6 | 8))
        .ok_or_else(|| {
            Error::new(
                0,
                format!("`{trimmed}` is not a colour: a hex value is `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`"),
            )
        })?;
    Ok(Spec::Hex(Hex {
        value,
        has_alpha: expanded.len() == 8,
    }))
}

/// The names, as one readable list for an error message.
fn vocabulary() -> String {
    NAMES.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;
