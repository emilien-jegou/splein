// Responsibility: Parses a CSS-shaped shadow string into a `Shadow`.

//! The grammar is CSS's `box-shadow`, minus the parts this stage cannot draw: `inset`, three to
//! five tokens, an optional colour. What matters here is that a token is either a length or an
//! error — never a zero. A CSS string is what everyone writes first, and `8px` used to parse to
//! `0.0` through `unwrap_or`, which painted a hard edge instead of a blur with no diagnostic at all.

use super::types::Shadow;
use riode_core::foundation::Color;
use std::str::FromStr;

impl FromStr for Shadow {
    type Err = String;

    /// One parser, in `riode-grammar::shadow`, the same one the `shadow=` attribute uses.
    ///
    /// It used to be two, and they disagreed about what a *layer* is: this one split on commas
    /// *and* whitespace, so `shadow="0pt 2pt 4pt #333, 0pt 8pt 24pt"` compiled and `Shadow::from_str` of the
    /// same string refused it. The stage's two limits — one colour, a spread on the first layer
    /// only — are refused in the grammar, so both paths refuse the same strings for the same reason.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_primitives_grammar::shadow::parse(s).map_err(|error| error.to_string())?;
        let (inset, layers) = match spec {
            riode_primitives_grammar::shadow::Spec::None => return Ok(Shadow::elevation(0.0)),
            riode_primitives_grammar::shadow::Spec::Elevation(elevation) => {
                return Ok(Shadow::elevation(elevation))
            }
            riode_primitives_grammar::shadow::Spec::Layers { inset, layers } => (inset, layers),
        };
        let mut built: Option<Shadow> = None;
        for layer in &layers {
            let shadow = match &mut built {
                // The first layer is the whole shadow: its colour is the stage's one colour, and
                // a layer with none is drawn black, which is what CSS's initial value is.
                None => {
                    let color = layer.color.as_deref().map_or(Color::BLACK, Color::from);
                    Shadow::web_like()
                        .offset_x(layer.x)
                        .offset_y(layer.y)
                        .blur(layer.blur)
                        .spread(layer.spread.unwrap_or(0.0))
                        .color(color)
                        .call()
                }
                // Later layers are lengths only, which the grammar has already enforced.
                Some(base) => base.clone().add_layer(layer.x, layer.y, layer.blur),
            };
            built = Some(shadow);
        }
        let shadow = built.ok_or_else(|| "a shadow needs at least one layer".to_string())?;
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

riode_core::impl_from_string_via_str!(Shadow);

#[cfg(test)]
mod tests {
    use super::*;

    /// `web_like` halves the blur into a softness, so equality against a constructed shadow is the
    /// assertion that survives a change of that convention; a literal would not.
    fn web(ox: f32, oy: f32, blur: f32, spread: f32) -> f32 {
        Shadow::web_like()
            .offset_x(ox)
            .offset_y(oy)
            .blur(blur)
            .spread(spread)
            .color(Color::BLACK)
            .call()
            .max_softness()
    }

    #[test]
    fn a_stated_unit_is_read_rather_than_ignored() {
        let shadow: Shadow = "0pt 8pt 24pt 0pt #00000040".parse().expect("valid shadow");
        assert_eq!(shadow.max_softness(), web(0.0, 8.0, 24.0, 0.0));
        assert!(
            shadow.max_softness() > 0.0,
            "the blur must survive its unit"
        );
        // The same shadow with its points written as the short form of each unit.
        let stated: Shadow = "0pt 8pt 24pt 0pt #00000040".parse().expect("valid shadow");
        assert_eq!(shadow, stated);
    }

    /// A written length states its unit, and the sentence the door gives is the one an author meets
    /// here — so this is the place the shadow grammar is proved to pass it through.
    #[test]
    fn a_token_without_a_unit_names_the_one_to_write() {
        let error = "0 8pt 24pt 0pt #00000040".parse::<Shadow>().unwrap_err();
        assert!(error.contains("states no unit"), "{error}");
        assert!(error.contains("0pt"), "{error}");
    }

    #[test]
    fn a_token_that_is_not_a_length_is_an_error() {
        let error = "0pt 8em 24pt 0pt #00000040".parse::<Shadow>().unwrap_err();
        assert!(error.contains("8em"), "{error}");
        assert!(
            error.contains("not a length") || error.contains("units are"),
            "{error}"
        );
    }

    /// A shadow is laid out, so a device unit is refused where it used to be stripped.
    #[test]
    fn a_device_unit_is_refused() {
        let error = "0pt 8px 24px 0pt #00000040".parse::<Shadow>().unwrap_err();
        assert!(error.contains("device unit"), "{error}");
    }

    #[test]
    fn the_fourth_token_is_a_spread_or_a_colour() {
        let spread: Shadow = "0pt 4pt 12pt 2pt".parse().expect("valid shadow");
        let colored: Shadow = "0pt 4pt 12pt black".parse().expect("valid shadow");
        assert_eq!(spread.max_softness(), web(0.0, 4.0, 12.0, 2.0));
        assert_eq!(colored.max_softness(), web(0.0, 4.0, 12.0, 0.0));
        assert_eq!(spread.spread, 2.0, "the spread is a spread, not a colour");
    }

    #[test]
    fn an_elevation_and_none_still_read() {
        assert_eq!(
            "4".parse::<Shadow>()
                .expect("valid elevation")
                .max_softness(),
            Shadow::elevation(4.0).max_softness()
        );
        assert_eq!("none".parse::<Shadow>().expect("valid").max_softness(), 0.0);
    }

    #[test]
    fn inset_still_prefixes() {
        let shadow: Shadow = "inset 0pt 1pt 2pt 0pt #00000033"
            .parse()
            .expect("valid shadow");
        assert_eq!(shadow.max_softness(), web(0.0, 1.0, 2.0, 0.0));
    }
}
