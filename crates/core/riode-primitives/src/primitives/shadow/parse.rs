// Responsibility: Parses a CSS-shaped shadow string into a `Shadow`.

//! The grammar is CSS's `box-shadow`, minus the parts this stage cannot draw: `inset`, three to
//! five tokens, an optional colour. What matters here is that a token is either a length or an
//! error — never a zero. A CSS string is what everyone writes first, and `8px` used to parse to
//! `0.0` through `unwrap_or`, which painted a hard edge instead of a blur with no diagnostic at all.

use super::types::Shadow;
use riode::foundation::Color;
use std::str::FromStr;

/// One length token: a number, optionally suffixed with `px`.
///
/// `px` is the only unit the stage knows, so it is the only one accepted — `em` needs a font size
/// this parser does not have, and treating it as pixels would be the same class of lie as parsing
/// it to zero. A bare number is accepted because px *is* the unit.
fn length(token: &str) -> Result<f32, String> {
    token
        .strip_suffix("px")
        .unwrap_or(token)
        .trim()
        .parse::<f32>()
        .map_err(|_| format!("`{token}` is not a length: write pixels, e.g. `8` or `8px`"))
}

impl FromStr for Shadow {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty".into());
        }
        let lower = s.to_lowercase();
        if lower == "none" {
            return Ok(Shadow::elevation(0.0));
        }
        let mut inset = false;
        let mut rest = lower.as_str();
        if let Some(stripped) = rest.strip_prefix("inset ") {
            inset = true;
            rest = stripped.trim();
        }
        // An elevation is one number and no other tokens: `4` is Material, not CSS.
        if let Ok(elevation) = rest.parse::<f32>() {
            let shadow = Shadow::elevation(elevation);
            return Ok(if inset { shadow.inset() } else { shadow });
        }
        let parts: Vec<&str> = rest
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|part| !part.is_empty())
            .collect();
        let shadow = match parts.as_slice() {
            [ox, oy, blur] => {
                Shadow::web_like(length(ox)?, length(oy)?, length(blur)?, 0.0, Color::BLACK)
            }
            // A fourth token is a spread if it reads as a length, and the colour if it does not —
            // the only ambiguity CSS itself has, resolved by the same test.
            [ox, oy, blur, fourth] => {
                let (spread, color) = match length(fourth) {
                    Ok(spread) => (spread, Color::BLACK),
                    Err(_) => (0.0, Color::from(*fourth)),
                };
                Shadow::web_like(length(ox)?, length(oy)?, length(blur)?, spread, color)
            }
            [ox, oy, blur, spread, color] => Shadow::web_like(
                length(ox)?,
                length(oy)?,
                length(blur)?,
                length(spread)?,
                Color::from(*color),
            ),
            _ => {
                return Err(format!(
                    "`{s}` is not a shadow: expected `x y blur [spread] [color]`"
                ))
            }
        };
        Ok(if inset { shadow.inset() } else { shadow })
    }
}

impl From<&str> for Shadow {
    /// A malformed shadow is a dev failure, never a silent zero: it panics in debug and paints no
    /// shadow in release. The loud half is the point — a shadow that lost its blur reads as a
    /// design choice, which is exactly the reading this file exists to prevent.
    fn from(s: &str) -> Self {
        match s.parse::<Shadow>() {
            Ok(shadow) => shadow,
            Err(message) => {
                debug_assert!(false, "invalid shadow `{s}`: {message}");
                Shadow::elevation(0.0)
            }
        }
    }
}

riode::impl_from_string_via_str!(Shadow);

#[cfg(test)]
mod tests {
    use super::*;

    /// `web_like` halves the blur into a softness, so equality against a constructed shadow is the
    /// assertion that survives a change of that convention; a literal would not.
    fn web(ox: f32, oy: f32, blur: f32, spread: f32) -> f32 {
        Shadow::web_like(ox, oy, blur, spread, Color::BLACK).max_softness()
    }

    #[test]
    fn units_are_stripped_rather_than_read_as_zero() {
        let shadow: Shadow = "0 8px 24px 0 #00000040".parse().expect("valid shadow");
        assert_eq!(shadow.max_softness(), web(0.0, 8.0, 24.0, 0.0));
        assert!(shadow.max_softness() > 0.0, "the blur must survive its unit");
        let unitless: Shadow = "0 8 24 0 #00000040".parse().expect("valid shadow");
        assert_eq!(shadow.max_softness(), unitless.max_softness());
    }

    #[test]
    fn a_token_that_is_not_a_length_is_an_error() {
        let error = "0 8em 24 0 #00000040".parse::<Shadow>().unwrap_err();
        assert!(error.contains("8em"), "{error}");
        assert!(error.contains("not a length"), "{error}");
    }

    #[test]
    fn the_fourth_token_is_a_spread_or_a_colour() {
        let spread: Shadow = "0 4px 12px 2px".parse().expect("valid shadow");
        let colored: Shadow = "0 4px 12px black".parse().expect("valid shadow");
        assert_eq!(spread.max_softness(), web(0.0, 4.0, 12.0, 2.0));
        assert_eq!(colored.max_softness(), web(0.0, 4.0, 12.0, 0.0));
        assert_eq!(spread.spread, 2.0, "the spread is a spread, not a colour");
    }

    #[test]
    fn an_elevation_and_none_still_read() {
        assert_eq!(
            "4".parse::<Shadow>().expect("valid elevation").max_softness(),
            Shadow::elevation(4.0).max_softness()
        );
        assert_eq!("none".parse::<Shadow>().expect("valid").max_softness(), 0.0);
    }

    #[test]
    fn inset_still_prefixes() {
        let shadow: Shadow = "inset 0 1px 2px 0 #00000033".parse().expect("valid shadow");
        assert_eq!(shadow.max_softness(), web(0.0, 1.0, 2.0, 0.0));
    }
}
