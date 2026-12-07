// Responsibility: Sizing intent specification, aspect ratio representation, and parsing for elements.

use std::str::FromStr;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Size {
    Fixed(f32),
    Percent(f32),
    /// Ratio of the window's width (`w="50vw"`), resolved at layout time.
    Vw(f32),
    /// Ratio of the window's height (`h="60vh"`), resolved at layout time.
    Vh(f32),
    /// Ratio of the window's *smaller* dimension (`w="80vmin"`): the square
    /// that fits the window, which no other unit states.
    Vmin(f32),
    /// Ratio of the window's *larger* dimension (`w="50vmax"`).
    Vmax(f32),
    Fit,
    Fill,
    Fold,
}

impl Size {
    /// Resolves a viewport unit against the window's logical px, so the layout
    /// pass sees a plain fixed px. A non-viewport size is itself.
    pub fn resolve_viewport(self, window: (f32, f32)) -> Self {
        let smaller = window.0.min(window.1);
        let larger = window.0.max(window.1);
        match self {
            Self::Vw(ratio) => Self::Fixed(window.0 * ratio),
            Self::Vh(ratio) => Self::Fixed(window.1 * ratio),
            Self::Vmin(ratio) => Self::Fixed(smaller * ratio),
            Self::Vmax(ratio) => Self::Fixed(larger * ratio),
            other => other,
        }
    }
}

impl Size {
    pub const fn fixed(value: f32) -> Self {
        Self::Fixed(value)
    }

    pub const fn fit() -> Self {
        Self::Fit
    }

    pub const fn fill() -> Self {
        Self::Fill
    }

    pub const fn percent(ratio: f32) -> Self {
        Self::Percent(ratio)
    }

    pub const fn fold() -> Self {
        Self::Fold
    }

    pub fn is_fill(&self) -> bool {
        matches!(self, Self::Fill)
    }

    pub fn is_fit(&self) -> bool {
        matches!(self, Self::Fit)
    }

    pub fn is_fold(&self) -> bool {
        matches!(self, Self::Fold)
    }
}

crate::impl_value_from_number!(Size, Size::Fixed);

impl FromStr for Size {
    type Err = String;

    /// The `w=`/`h=` grammar, read as a value — the same parser the attribute uses.
    ///
    /// This was a second implementation and it was the *stricter* one in the one place that hurt:
    /// `w="100px"` compiled (every other length in the DSL takes a suffix) and `Size::from("100px")`
    /// parsed the whole token as a number and panicked. One parser now, so a theme file and a view
    /// cannot disagree about the most common size in the language.
    fn from_str(s: &str) -> Result<Self, String> {
        Ok(match riode_grammar::sizing::parse(s).map_err(|error| error.to_string())? {
            riode_grammar::sizing::Spec::Fixed(px) => Size::Fixed(px),
            riode_grammar::sizing::Spec::Percent(ratio) => Size::Percent(ratio),
            riode_grammar::sizing::Spec::Vw(ratio) => Size::Vw(ratio),
            riode_grammar::sizing::Spec::Vh(ratio) => Size::Vh(ratio),
            riode_grammar::sizing::Spec::Vmin(ratio) => Size::Vmin(ratio),
            riode_grammar::sizing::Spec::Vmax(ratio) => Size::Vmax(ratio),
            riode_grammar::sizing::Spec::Fit => Size::Fit,
            riode_grammar::sizing::Spec::Fill => Size::Fill,
            riode_grammar::sizing::Spec::Fold => Size::Fold,
        })
    }
}

impl From<&str> for Size {
    /// A malformed size is a dev failure, never a silent zero: it panics in debug and asks for the
    /// content's size in release. A box that collapsed to nothing reads as a layout bug, which is the
    /// reading this twin exists to prevent.
    ///
    /// Release used to answer `Fit` in silence, which was the third policy — the same door serves
    /// `w={stored_string}` through `impl_str_prop!`, and a run-time string nobody can read must say
    /// so once rather than quietly change the box.
    fn from(s: &str) -> Self {
        match s.parse::<Size>() {
            Ok(size) => size,
            Err(message) => {
                debug_assert!(false, "invalid size `{s}`: {message}");
                crate::foundation::conversions::warn_once(&format!(
                    "riode: `{s}` is not a size value: {message} — `fit` was used instead"
                ));
                Size::Fit
            }
        }
    }
}

crate::impl_from_string_via_str!(Size);

/// Width-to-height ratio (`width / height`) for aspect-ratio sizing.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct AspectRatio(pub f32);

impl AspectRatio {
    pub fn new(ratio: f32) -> Option<Self> {
        if ratio.is_finite() && ratio > 0.0 {
            Some(Self(ratio))
        } else {
            None
        }
    }

    pub fn ratio(self) -> f32 {
        self.0
    }
}

impl From<f32> for AspectRatio {
    fn from(value: f32) -> Self {
        Self(if value.is_finite() && value > 0.0 {
            value
        } else {
            1.0
        })
    }
}

fn parse_aspect_ratio(s: &str) -> Option<AspectRatio> {
    let s = s.trim();
    if let Some((a, b)) = s.split_once('/') {
        let a: f32 = a.trim().parse().ok()?;
        let b: f32 = b.trim().parse().ok()?;
        if b != 0.0 {
            return Some(AspectRatio::from(a / b));
        }
        return None;
    }
    if let Some((a, b)) = s.split_once(':') {
        let a: f32 = a.trim().parse().ok()?;
        let b: f32 = b.trim().parse().ok()?;
        if b != 0.0 {
            return Some(AspectRatio::from(a / b));
        }
        return None;
    }
    if let Ok(v) = s.parse::<f32>() {
        return Some(AspectRatio::from(v));
    }
    None
}

impl FromStr for AspectRatio {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        parse_aspect_ratio(s).ok_or_else(|| format!("bad aspect_ratio: {s}"))
    }
}

/// A size with the bounds it must respect: what `w=clamp(280, "fill", 600)` produces.
///
/// One value rather than three props because the three are one decision — how big is this box —
/// and because the fold is where the rule lives: the bounds are written onto the same style fields
/// `min_w`/`max_w` write, so `w=clamp(280, "fill", 600)` and `w="fill" min_w=280 max_w=600` are the
/// same box by construction rather than by agreement between two code paths.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Sizing {
    pub min: Option<f32>,
    pub size: Size,
    pub max: Option<f32>,
}

impl Sizing {
    /// A size with no bounds of its own.
    pub const fn of(size: Size) -> Self {
        Self {
            min: None,
            size,
            max: None,
        }
    }

    /// A size that is never below `min` and never above `max`.
    pub const fn clamp(min: f32, size: Size, max: f32) -> Self {
        Self {
            min: Some(min),
            size,
            max: Some(max),
        }
    }

    /// The three style answers this stands for: the intent, and the bounds it declares (if any).
    ///
    /// A bound that was not declared is `None` rather than a default, so a `Sizing` never overrides
    /// a `min_w` prop that the caller wrote separately.
    pub fn fold(self) -> (Size, Option<f32>, Option<f32>) {
        (self.size, self.min, self.max)
    }
}

impl From<Size> for Sizing {
    fn from(size: Size) -> Self {
        Self::of(size)
    }
}

impl From<f32> for Sizing {
    fn from(px: f32) -> Self {
        Self::of(Size::Fixed(px))
    }
}

impl From<i32> for Sizing {
    fn from(px: i32) -> Self {
        Self::of(Size::Fixed(px as f32))
    }
}

impl From<u32> for Sizing {
    fn from(px: u32) -> Self {
        Self::of(Size::Fixed(px as f32))
    }
}

impl From<&str> for Sizing {
    fn from(s: &str) -> Self {
        Self::of(Size::from(s))
    }
}

impl From<String> for Sizing {
    fn from(s: String) -> Self {
        Self::of(Size::from(s.as_str()))
    }
}

#[cfg(test)]
mod sizing_tests {
    use super::*;

    /// The gate for T1.19: `clamp(280, "fill", 600)` is the same box as the three-prop spelling.
    #[test]
    fn a_clamp_is_the_same_box_as_three_props() {
        let clamped = crate::dsl::prop::clamp(280, "fill", 600);
        assert_eq!(clamped.fold(), (Size::Fill, Some(280.0), Some(600.0)));
        let spelled = Sizing {
            min: Some(280.0),
            size: Size::Fill,
            max: Some(600.0),
        };
        assert_eq!(clamped.fold(), spelled.fold());
    }

    #[test]
    fn a_plain_size_declares_no_bounds() {
        assert_eq!(Sizing::from(240.0).fold(), (Size::Fixed(240.0), None, None));
        assert_eq!(Sizing::from("fill").fold(), (Size::Fill, None, None));
    }

    /// The gate for T3.3: the grammar takes all four viewport units, and the
    /// smaller/larger pair resolves against the window they name.
    #[test]
    fn the_four_viewport_units_parse_and_resolve() {
        assert_eq!(Size::from("100vw"), Size::Vw(1.0));
        assert_eq!(Size::from("60vh"), Size::Vh(0.6));
        assert_eq!(Size::from("80vmin"), Size::Vmin(0.8));
        assert_eq!(Size::from("50vmax"), Size::Vmax(0.5));
        let window = (1200.0, 800.0);
        assert_eq!(Size::Vmin(0.8).resolve_viewport(window), Size::Fixed(640.0), "vmin is the smaller side");
        assert_eq!(Size::Vmax(0.5).resolve_viewport(window), Size::Fixed(600.0), "vmax is the larger side");
        assert_eq!(Size::Vw(0.5).resolve_viewport(window), Size::Fixed(600.0));
        assert_eq!(Size::Vh(0.5).resolve_viewport(window), Size::Fixed(400.0));
        // On a portrait window vmin and vmax swap sides with it.
        let portrait = (600.0, 1200.0);
        assert_eq!(Size::Vmin(1.0).resolve_viewport(portrait), Size::Fixed(600.0));
        assert_eq!(Size::Vmax(1.0).resolve_viewport(portrait), Size::Fixed(1200.0));
    }
}
