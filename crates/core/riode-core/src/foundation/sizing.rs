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
    /// The content's preferred size.
    Fit,
    /// The content's **minimum** size: for a run of text, the longest stretch it cannot break.
    /// The same number the shrink floor uses, written on purpose.
    FitMin,
    /// The content's **maximum** size: the whole content with nothing wrapping it.
    FitMax,
    /// Nobody stated a size, so the box takes its content's — `w="auto"`, and the value every style
    /// starts from.
    ///
    /// Distinct from [`Size::Fit`] although both measure like content, and the difference is the only
    /// thing they disagree about: `fit` is an author *saying* "my content decides", so a container's
    /// `items="stretch"` must not override it, while an unstated size is the container's to fill —
    /// which is what `stretch` means in CSS too. It is also the word an arm uses to give a stated size
    /// back when its condition stops holding (`if compact { w="auto" }`).
    Auto,
    /// As large as the parent allows, shared with its siblings by `weight`.
    ///
    /// `fill` is `fill(1)`. The weight is part of the *size* rather than a `grow=` beside it, because
    /// it answers the same question the size does — how much main-axis room this box claims — and two
    /// attributes for one answer is how `w="fill" grow=2` came to be a spelling nobody could predict
    /// from either half.
    Fill {
        /// The allocation weight, at least 1.
        weight: u16,
    },
    Fold,
}

/// Which of a box's three intrinsic widths a size reads.
///
/// Three because content has two ends and a middle: the narrowest it can be without breaking, the
/// size it settles at in the space it is offered, and the size it would take if nothing wrapped it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Intrinsic {
    /// The minimum: the longest unbreakable stretch of a run.
    Min,
    /// The preferred size at the offered space — what `fit` and an unstated size read.
    #[default]
    Preferred,
    /// The maximum: the whole content, unwrapped.
    Max,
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

    /// The minimum intrinsic size (`w="fit(min)"`): the narrowest this content can be.
    pub const fn fit_min() -> Self {
        Self::FitMin
    }

    /// The maximum intrinsic size (`w="fit(max)"`): the content with nothing wrapping it.
    pub const fn fit_max() -> Self {
        Self::FitMax
    }

    /// A share of the parent's main-axis space: `w="fill"` as a value.
    pub const fn fill() -> Self {
        Self::Fill { weight: 1 }
    }

    /// A *weighted* share — `w="fill(2)"` as a value. `fill()` is `fill_weight(1)`.
    pub const fn fill_weight(weight: u16) -> Self {
        Self::Fill { weight }
    }

    /// How much of the parent's main-axis free space this intent claims: `fill(n)` is `n`, and every
    /// other size claims none of it.
    ///
    /// `fold` is not here on purpose — it takes the space it is *offered* and stops at its content,
    /// which the allocator reads as weight one with a content ceiling, not as an authored share.
    pub fn weight(&self) -> f32 {
        match self {
            Self::Fill { weight } => f32::from(*weight),
            _ => 0.0,
        }
    }

    pub const fn percent(ratio: f32) -> Self {
        Self::Percent(ratio)
    }

    pub const fn fold() -> Self {
        Self::Fold
    }

    pub fn is_fill(&self) -> bool {
        matches!(self, Self::Fill { .. })
    }

    pub fn is_fit(&self) -> bool {
        matches!(self, Self::Fit)
    }

    /// Whether the box takes its content's size — either an unstated size or a stated `fit`.
    ///
    /// Every sizing read that asks "does the content decide?" wants this rather than [`Self::is_fit`];
    /// the narrower question, "did the author state this?", is [`Self::is_stated`], and only the
    /// cross-axis stretch asks it.
    pub fn measures_content(&self) -> bool {
        matches!(self, Self::Auto | Self::Fit | Self::FitMin | Self::FitMax)
    }

    /// Which intrinsic measurement this size asks for, when it asks for one.
    ///
    /// `Fit` and an unstated size read the *preferred* measure; the two `fit(…)` words read the ends
    /// of the same content, and the difference is a measurement rather than a rule — which is why the
    /// engine asks this question instead of matching on the enum at each site.
    pub fn intrinsic_kind(&self) -> Intrinsic {
        match self {
            Self::FitMin => Intrinsic::Min,
            Self::FitMax => Intrinsic::Max,
            _ => Intrinsic::Preferred,
        }
    }

    /// Whether the content decides this axis *because there is nothing else to divide*.
    ///
    /// [`measures_content`](Self::measures_content) answers for the sizes that always measure; a
    /// **`fill` offered an unbounded axis** joins them, because a weighted size divides free space and
    /// an unbounded axis has no free space — only a bound. Both remaining answers are wrong: zero
    /// loses a box that asked to be as big as it could, and the bound is infinity, which a parent that
    /// measured it would then adopt. Content is the answer the track side already gives (`fill` and
    /// `clamp` read their content on an indefinite axis, `layout/tracks.rs`), so the item and the
    /// track agree about what "fill with nothing to fill" means.
    pub fn resolves_from_content(&self, bound: f32) -> bool {
        self.measures_content() || (self.is_fill() && !bound.is_finite())
    }

    /// Whether this size is something the author wrote, as opposed to the unstated default.
    pub fn is_stated(&self) -> bool {
        !matches!(self, Self::Auto)
    }

    /// The unstated size, spelled once for the default styles that want it.
    pub const fn auto() -> Self {
        Self::Auto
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
    /// This was a second implementation once, and it was the *stricter* one in the one place that
    /// hurt: `Size::from("100px")` parsed the whole token as a number and panicked while the attribute
    /// compiled. One parser now, so a theme file and a view cannot disagree about the most common size
    /// in the language — and both refuse a device unit, for the reason `riode_grammar::length` states.
    ///
    /// A *bounded* size is not one: `Size` has nowhere to put a bound, so the three bounded words are
    /// refused here and [`Sizing`] is the door that reads them.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_grammar::sizing::parse(s).map_err(|error| error.to_string())?;
        unbounded(spec)
    }
}

/// A `Spec` as the plain size it is, or the refusal a bound earns at this door.
fn unbounded(spec: riode_grammar::sizing::Spec) -> Result<Size, String> {
    use riode_grammar::sizing::Spec;
    Ok(match spec {
        Spec::Fixed(px) => Size::Fixed(px),
        Spec::Percent(ratio) => Size::Percent(ratio),
        Spec::Vw(ratio) => Size::Vw(ratio),
        Spec::Vh(ratio) => Size::Vh(ratio),
        Spec::Vmin(ratio) => Size::Vmin(ratio),
        Spec::Vmax(ratio) => Size::Vmax(ratio),
        Spec::Fit => Size::Fit,
        Spec::FitMin => Size::FitMin,
        Spec::FitMax => Size::FitMax,
        Spec::Auto => Size::Auto,
        Spec::Fill { weight } => Size::Fill { weight },
        Spec::Fold => Size::Fold,
        // `min(…)`, `max(…)` and `clamp(…)` are one shape: a size plus bounds, which is a `Sizing`.
        Spec::Min { .. } | Spec::Max { .. } | Spec::Clamp { .. } => {
            return Err(
                "a bounded size (`min(…)`, `max(…)`, `clamp(…)`) is a `Sizing`, not a `Size`: \
                 write it on `w=`/`h=`, which read the whole grammar"
                    .to_string(),
            )
        }
    })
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

/// A size with the bounds it must respect: what `w="clamp(280pt, fill, 600pt)"` produces.
///
/// One value rather than three props because the three are one decision — how big is this box —
/// and because the fold is where the rule lives: the bounds are written onto the same style fields
/// `min-w`/`max-w` write, so `w="clamp(280pt, fill, 600pt)"` and `w="fill" min-w=280 max-w=600` are the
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

    /// The size, never above `max` px — `w="min(100%, 600pt)"`.
    ///
    /// The bound is written onto the same style field `max_w` writes, so a bounded size and the two
    /// props are one box by construction rather than by agreement between two code paths.
    pub fn capped(self, max: f32) -> Self {
        Self {
            max: Some(max),
            ..self
        }
    }

    /// The size, never below `min` px — `w="max(200pt, 30%)"`.
    pub fn floored(self, min: f32) -> Self {
        Self {
            min: Some(min),
            ..self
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

impl FromStr for Sizing {
    type Err = String;

    /// The whole `w=` grammar, including the three words a `Size` cannot say.
    ///
    /// `w="clamp(240pt, fill, 480pt)"` is the spelling of a box with both bounds, and it is one value
    /// rather than a function call at the call site: the bounds land on the same style fields
    /// `min-w`/`max-w` write, so the two spellings are one box by construction.
    fn from_str(s: &str) -> Result<Self, String> {
        use riode_grammar::sizing::Spec;
        let spec = riode_grammar::sizing::parse(s).map_err(|error| error.to_string())?;
        Ok(match spec {
            Spec::Min { size, bound } => Self::of(unbounded(*size)?).capped(bound),
            Spec::Max { size, bound } => Self::of(unbounded(*size)?).floored(bound),
            Spec::Clamp {
                floor,
                size,
                ceiling,
            } => Self::clamp(floor, unbounded(*size)?, ceiling),
            other => Self::of(unbounded(other)?),
        })
    }
}

impl From<&str> for Sizing {
    /// The same degradation `Size` gives a run-time string: name it once in debug, answer the
    /// content's size in release rather than a box that silently vanished.
    fn from(s: &str) -> Self {
        match s.parse::<Sizing>() {
            Ok(sizing) => sizing,
            Err(message) => {
                debug_assert!(false, "invalid size `{s}`: {message}");
                crate::foundation::conversions::warn_once(&format!(
                    "riode: `{s}` is not a size value: {message} — `fit` was used instead"
                ));
                Self::of(Size::Fit)
            }
        }
    }
}

impl From<String> for Sizing {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

#[cfg(test)]
mod sizing_tests {
    use super::*;

    /// The gate for T1.19, and the reason the word matters: `w="clamp(280pt, fill, 600pt)"` is the same
    /// box as the three-attribute spelling, so the grammar and the props cannot disagree.
    #[test]
    fn a_clamp_is_the_same_box_as_three_props() {
        let clamped: Sizing = "clamp(280pt, fill, 600pt)".into();
        assert_eq!(clamped.fold(), (Size::fill(), Some(280.0), Some(600.0)));
        let spelled = Sizing {
            min: Some(280.0),
            size: Size::fill(),
            max: Some(600.0),
        };
        assert_eq!(clamped.fold(), spelled.fold());
    }

    #[test]
    fn a_plain_size_declares_no_bounds() {
        assert_eq!(Sizing::from(240.0).fold(), (Size::Fixed(240.0), None, None));
        assert_eq!(Sizing::from("fill").fold(), (Size::fill(), None, None));
    }

    /// A `fill` divides free space, and an unbounded axis has none — so the box reads its content
    /// there, which is the same answer the track side gives. The alternative readings are the two that
    /// cannot be right: zero loses the box, and the bound is infinity, which a parent that measured it
    /// would adopt.
    #[test]
    fn a_fill_on_an_unbounded_axis_reads_its_content() {
        assert!(Size::fill().resolves_from_content(f32::INFINITY));
        assert!(
            !Size::fill().resolves_from_content(600.0),
            "a bounded axis is what a fill is for"
        );
        assert!(
            !Size::fold().resolves_from_content(f32::INFINITY),
            "`fold` caps a size it already has an allocation for; it is not weighted space"
        );
        for content in [Size::Auto, Size::Fit] {
            assert!(content.resolves_from_content(600.0), "content decides, bounded or not");
            assert!(content.resolves_from_content(f32::INFINITY));
        }
        for stated in [Size::Fixed(40.0), Size::Percent(0.5), Size::Vw(0.5)] {
            assert!(
                !stated.resolves_from_content(f32::INFINITY),
                "a stated size is stated, whatever the axis"
            );
        }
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
