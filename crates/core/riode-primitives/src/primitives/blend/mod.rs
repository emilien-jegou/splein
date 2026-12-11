// Single responsibility: First-class Blend primitive for material stages, effect chains, and leaf elements.

use riode_core::foundation::Chain;
use riode_core::foundation::{BlendMode, Geo, Pass};
use riode_core::reactive::prop::{IntoProp, Prop};
// The blend library is the composer's text, and this crate does not re-export it: a composed group
// wraps its body in it whatever stages the group carries, so nothing here reads it. The re-export
// existed while `riode-render-contract` was a crate (`roadmap/crate-migration.md`, C7), and it was
// the one edge that would have given the vocabulary a `wgpu` dependency.

/// First-class Blend primitive. Can be used in `composite=[...]`, a surface phase, or on leaf props.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Blend {
    pub mode: BlendMode,
}

#[allow(non_upper_case_globals)]
impl Blend {
    pub const fn new(mode: BlendMode) -> Self {
        Self { mode }
    }

    // Direct constructors matching Fill::new()
    pub const fn normal() -> Self {
        Self::new(BlendMode::Normal)
    }
    pub const fn multiply() -> Self {
        Self::new(BlendMode::Multiply)
    }
    pub const fn screen() -> Self {
        Self::new(BlendMode::Screen)
    }
    pub const fn overlay() -> Self {
        Self::new(BlendMode::Overlay)
    }
    pub const fn additive() -> Self {
        Self::new(BlendMode::Additive)
    }
    pub const fn darken() -> Self {
        Self::new(BlendMode::Darken)
    }
    pub const fn lighten() -> Self {
        Self::new(BlendMode::Lighten)
    }
    pub const fn color_dodge() -> Self {
        Self::new(BlendMode::ColorDodge)
    }
    pub const fn color_burn() -> Self {
        Self::new(BlendMode::ColorBurn)
    }
    pub const fn hard_light() -> Self {
        Self::new(BlendMode::HardLight)
    }
    pub const fn soft_light() -> Self {
        Self::new(BlendMode::SoftLight)
    }
    pub const fn difference() -> Self {
        Self::new(BlendMode::Difference)
    }
    pub const fn exclusion() -> Self {
        Self::new(BlendMode::Exclusion)
    }
    pub const fn hue() -> Self {
        Self::new(BlendMode::Hue)
    }
    pub const fn saturation() -> Self {
        Self::new(BlendMode::Saturation)
    }
    pub const fn color() -> Self {
        Self::new(BlendMode::Color)
    }
    pub const fn luminosity() -> Self {
        Self::new(BlendMode::Luminosity)
    }

    // Associated constants so <Group composite=Blend::Multiply> works directly
    pub const Normal: Self = Self::normal();
    pub const Multiply: Self = Self::multiply();
    pub const Screen: Self = Self::screen();
    pub const Overlay: Self = Self::overlay();
    pub const Additive: Self = Self::additive();
    pub const Darken: Self = Self::darken();
    pub const Lighten: Self = Self::lighten();
    pub const ColorDodge: Self = Self::color_dodge();
    pub const ColorBurn: Self = Self::color_burn();
    pub const HardLight: Self = Self::hard_light();
    pub const SoftLight: Self = Self::soft_light();
    pub const Difference: Self = Self::difference();
    pub const Exclusion: Self = Self::exclusion();
    pub const Hue: Self = Self::hue();
    pub const Saturation: Self = Self::saturation();
    pub const Color: Self = Self::color();
    pub const Luminosity: Self = Self::luminosity();
}

impl From<BlendMode> for Blend {
    fn from(mode: BlendMode) -> Self {
        Self { mode }
    }
}

impl From<Blend> for BlendMode {
    fn from(b: Blend) -> Self {
        b.mode
    }
}

/// A blend contribution: no body, no uniforms, only how the chain lands.
impl Pass for Blend {
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn blend_mode(&self) -> BlendMode {
        self.mode
    }
}

impl IntoProp<Chain> for Blend {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::from(self.mode))
    }
}
