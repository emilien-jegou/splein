// Responsibility: The LiquidGlassKit fragment as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, tightest_corner, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/liquid-glass-kit/glass.wgsl");

/// `LiquidGlass.regular`, field for field.
const THICKNESS: f32 = 10.0;
const REFRACTIVE_INDEX: f32 = 1.5;
const DISPERSION: f32 = 5.0;
const MERGE_SMOOTHNESS: f32 = 0.2;
const FRESNEL_RANGE: f32 = 70.0;
const FRESNEL_SHARPNESS: f32 = 0.0;
/// `LiquidGlass.regular` ships `fresnelIntensity: 0`. Raised to 0.35 in an earlier pass so
/// the rim had something to show, which laid a white veil over the whole face; the preset's
/// own value stands, and the glare below is the rim the material actually asks for.
const FRESNEL_INTENSITY: f32 = 0.0;
const GLARE_RANGE: f32 = 30.0;
const GLARE_CONVERGENCE: f32 = 0.1;
const GLARE_BIAS: f32 = 1.0;
const GLARE_INTENSITY: f32 = 0.1;
const GLARE_SHARPNESS: f32 = -0.15;
/// `-pi/4`, `LiquidGlass.regular`'s `glareDirectionOffset`.
const GLARE_DIRECTION: f32 = -core::f32::consts::FRAC_PI_4;
/// `LiquidGlass.regular`'s material tint is the system background at alpha 0.8; the
/// `thumb` preset's near-clear cool tint is used instead so the panel stays readable.
const TINT: [f32; 4] = [0.9, 0.95, 1.0, 0.15];
const BLUR_RADIUS: f32 = 0.3;
/// `1414 * edgeShiftFactor * 0.05`, the peak displacement the shader can ask for.
const REACH: f32 = 79.0;

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_kit, order = 600, ctor = new, args = ())]
pub struct LabKit;

impl LabKit {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabKit {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabKit {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabKit {
    fn body(&self) -> &'static str {
        WGSL
    }

    /// Its Fresnel and glare terms run in LCH, which means the body decodes to linear light and
    /// re-encodes inside itself (`kit_linearize` / `kit_xyz_to_srgb`) rather than declaring
    /// `Space::Gamma` and wrapping the whole group.
    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::EncodedBody]
    }

    fn param_lanes(&self) -> usize {
        28
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        let half_size = half_extents(geo);
        let roundness = if geo.exponent > 0.0 { geo.exponent } else { 2.0 };
        let lanes = [
            [half_size[0], half_size[1], tightest_corner(geo), roundness],
            [THICKNESS, REFRACTIVE_INDEX, DISPERSION, MERGE_SMOOTHNESS],
            [FRESNEL_RANGE, FRESNEL_INTENSITY, FRESNEL_SHARPNESS, TINT[0]],
            [TINT[1], TINT[2], TINT[3], BLUR_RADIUS],
            [
                GLARE_RANGE,
                GLARE_CONVERGENCE,
                GLARE_BIAS,
                GLARE_INTENSITY,
            ],
            [GLARE_SHARPNESS, GLARE_DIRECTION, 0.0, 0.0],
            // One rectangle: the smooth-union path stays wired but unused.
            [0.0, 0.0, 0.0, 0.0],
        ];
        write_lanes(target, &lanes);
    }

    /// `blurRadius`, the MPS Gaussian the material runs over its capture. The pass asks the
    /// pyramid for that sigma and for the sharp level, which is the whole of its backdrop
    /// contract.
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        BLUR_RADIUS
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        // The reach is not a taste: `offset = -normal * edgeShift * 0.05 * aspect * surface`
        // with `normal = 1414 / surface_h` collapses to `1414 * edgeShift * 0.05` device px,
        // i.e. at most `79` whatever the element and surface are. Anything smaller than the
        // sampling reach reads unwritten snapshot texels in the outermost band.
        Reach::sampling(Outsets::all(REACH + BLUR_RADIUS + 8.0))
    }
}
