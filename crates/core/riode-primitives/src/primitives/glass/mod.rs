pub const MODULAR_GLASS_WGSL: &str = include_str!("modular_glass.wgsl");

// Concrete implementations for modular glass stages.
// These are placed here as the shader crate is the source of truth for WGSL.
// The Stage/Material traits are defined in riode; riode may re-export or use these.

pub mod stage_mask {
    pub const REFRACT: u32 = 1;
    pub const FROST: u32 = 2;
    pub const BEER: u32 = 4;
    pub const FILL: u32 = 8;
}

pub const K_MODULAR_FLOATS: usize = 64;

pub const W_STAGEMASK: usize = 0;
pub const W_CORNERS: usize = 4;
pub const W_REFRACT_A: usize = 8;
pub const W_REFRACT_B: usize = 12;
pub const W_ORIGIN: usize = 16;
pub const W_FROST: usize = 20;
pub const W_BEER: usize = 28;
pub const W_FILL: usize = 32;

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Effect, EffectStage, Geo, LayerPaint};
use riode_elements_macros::ViewProps;

pub const FIGMA_GLASS_WGSL: &str = include_str!("figma_glass.wgsl");

/// Figma Glass controls. Builder defaults match the Flutter package defaults.
#[derive(Clone, Copy, Debug, PartialEq, bon::Builder)]
pub struct Glass {
    /// Light angle in degrees; 0° points down from the top, positive clockwise.
    #[builder(default = -45.0)]
    pub light_angle: f32,
    /// Light intensity in 0..1 (Figma's 0..100%).
    #[builder(default = 0.8)]
    pub light_intensity: f32,
    /// Refraction strength in Figma's 0..100 range.
    #[builder(default = 0.0)]
    pub refraction: f32,
    /// Bevel depth in logical pixels, clamped to 0..100 and half the short side.
    #[builder(default = 20.0)]
    pub depth: f32,
    /// RGB dispersion in Figma's 0..100 range.
    #[builder(default = 0.0)]
    pub dispersion: f32,
    /// Frost blur amount in Figma's 0..100 range.
    #[builder(default = 4.0)]
    pub frost: f32,
    /// Refraction spread in Figma's 0..100 range.
    #[builder(default = 0.0)]
    pub splay: f32,
}

impl EffectStage for Glass {
    fn wgsl_source(&self) -> &'static str {
        FIGMA_GLASS_WGSL
    }

    fn uniform_size(&self) -> usize {
        48
    }

    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) {
        let values = [
            self.light_angle,
            self.light_intensity.clamp(0.0, 1.0),
            self.refraction.clamp(0.0, 100.0) / 100.0,
            self.depth.clamp(0.0, 100.0),
            self.dispersion.clamp(0.0, 100.0) / 100.0,
            self.frost.clamp(0.0, 100.0),
            self.splay.clamp(0.0, 100.0) / 100.0,
            geo.exponent,
            geo.corners[0],
            geo.corners[1],
            geo.corners[2],
            geo.corners[3],
        ];
        for (index, value) in values.iter().enumerate() {
            buffer[index * 4..(index + 1) * 4].copy_from_slice(&value.to_ne_bytes());
        }
    }

    fn requires_backdrop(&self) -> bool {
        true
    }

    fn backdrop_outsets(&self, geo: &Geo) -> f32 {
        let bevel = self
            .depth
            .clamp(0.0, 100.0)
            .min(geo.half_min())
            .max(1.0);
        // Match RenderGlass's crop pad: bevel reach plus three blur sigmas.
        bevel + self.frost.clamp(0.0, 100.0) * 0.35 * 3.0 + 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, ViewProps)]
#[prop(name = glass, order = 600, ctor = new, args = Glass)]
pub struct GlassProp(Glass);

impl GlassProp {
    pub fn new(settings: Glass) -> Self {
        Self(settings)
    }
}

impl ApplyGroupProp for GlassProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_stage(self.0),
            None => Effect::collect([self.0]),
        });
    }
}

#[derive(Clone, Debug)]
pub struct GlassStyle;

#[derive(Clone, Debug)]
pub struct GlassLayer;

#[derive(Clone, Debug)]
pub struct GlassParams;

#[derive(Clone, Debug)]
pub struct GlassUniforms;

#[derive(Clone, Debug)]
pub struct ToneCurve {
    pub knots: [f32; 9],
    pub small_knots: [f32; 9],
    pub small_lo: f32,
    pub small_hi: f32,
    pub luma_mix: f32,
    pub lift: f32,
    pub lift_knee: f32,
    pub lift_size_ref: f32,
}

#[derive(Clone, Debug)]
pub struct GlassPressGeometry {
    pub translation: (f32, f32),
    pub scale_x: f32,
    pub scale_y: f32,
}

#[derive(Clone, Debug)]
pub struct GlassPress;

impl GlassPress {
    pub fn is_active(&self) -> bool {
        false
    }
    pub fn geometry(&self, _motion: &()) -> GlassPressGeometry {
        GlassPressGeometry {
            translation: (0.0, 0.0),
            scale_x: 1.0,
            scale_y: 1.0,
        }
    }
    pub fn geometry_for(&self, _motion: &(), _touch: (f32, f32)) -> GlassPressGeometry {
        GlassPressGeometry {
            translation: (0.0, 0.0),
            scale_x: 1.0,
            scale_y: 1.0,
        }
    }
    pub fn advance(&mut self) {}
    pub fn up(&mut self, _motion: &()) {}
    pub fn retarget_down(&mut self, _touch: (f32, f32), _w: f32, _h: f32, _motion: &()) {}
    pub fn move_to(&mut self, _touch: (f32, f32)) {}
    pub fn last_touch(&self) -> (f32, f32) {
        (0.0, 0.0)
    }
    pub fn down(touch: (f32, f32), w: f32, h: f32, motion: &()) -> Self {
        GlassPress
    }
}
